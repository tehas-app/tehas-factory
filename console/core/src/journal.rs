//! One write to GitHub through the action journal of the state store (section
//! 5 of its spec): intended, attempted, then settled with its typed result. A
//! write the journal could not record is not made. A poll and a cycle write
//! through this one path. Each brings its own store call: a poll's next read
//! decides a lost write again, and nothing decides a cycle's report again, so
//! a cycle asks a busy store again, and then makes the write with no row.

pub mod settle;

use crate::read_only;
use serde_json::{json, Value};
use tehas_ports::{
    At, Blobs, Blueprints, Board, ChangeNo, CodeHost, Got, Outcome, Passing, Receipt, Sent, Sha256,
    TicketKey, Tickets, Write, Writes,
};

/// The most the issue column holds, as `--issue` takes it: ten digits.
pub const ISSUE_MAX: i64 = 9_999_999_999;

/// The number of the ticket, blueprint or change a write is on, as the
/// issue column holds it and a settle reads it: above 0, at most ten
/// digits. None for a write on no number (a ticket keyed by text, a new
/// item, a mark, target, commit or release): the store refuses its row, so
/// it is not sent, until a settle reads a row by its write (T4.7); a
/// comment's edit is keyed by the `--issue` its caller gives (`row_issue`).
/// Every variant is named, so a new one is decided here.
pub fn issue_of(w: &Write) -> Option<i64> {
    let n = match w {
        Write::Mark { ticket, .. }
        | Write::Unmark { ticket, .. }
        | Write::Close { ticket, .. }
        | Write::TicketNote { ticket, .. }
        | Write::EditTicket { ticket, .. }
        | Write::SetKind { ticket, .. }
        | Write::WaitOn { ticket, .. }
        | Write::StopWaiting { ticket, .. }
        | Write::Assign { ticket, .. }
        | Write::SetTarget { ticket, .. }
        | Write::AddPart { parent: ticket, .. } => match ticket {
            TicketKey::Number(n) => n.get(),
            TicketKey::Key(_) => return None,
        },
        Write::EditBlueprint { no, .. } | Write::Comment { on: no, .. } => no.get(),
        Write::EditChange { no, .. }
        | Write::MarkChange { no, .. }
        | Write::UnmarkChange { no, .. }
        | Write::CommentChange { no, .. }
        | Write::CloseChange { no }
        | Write::Merge { no, .. }
        | Write::MergeAs { no, .. }
        | Write::SetDraft { no, .. } => no.get(),
        Write::FileTicket(_)
        | Write::NewTarget { .. }
        | Write::EditTarget { .. }
        | Write::Prepare
        | Write::EnsureMark(_)
        | Write::OpenBlueprint(_)
        | Write::EditComment { .. }
        | Write::OpenChange(_)
        | Write::Propose(_)
        | Write::Tag { .. }
        | Write::Unknown => return None,
        // The ports may add a write (`non_exhaustive`): refused until it
        // is named above.
        _ => return None,
    };
    i64::try_from(n)
        .ok()
        .filter(|n| (1..=ISSUE_MAX).contains(n))
}

/// The change a merge of either form merges; None for any other write.
fn merged(w: &Write) -> Option<ChangeNo> {
    match w {
        Write::Merge { no, .. } | Write::MergeAs { no, .. } => Some(*no),
        _ => None,
    }
}

/// Whether `write` waits while the end of `earlier` is not known: it sets
/// otherwise what that one sets, or both merge the same change, whatever
/// their form or head, so no merge is sent again on a lost answer.
fn waits_for(write: &Write, earlier: &Write) -> bool {
    write.undoes(earlier) || merged(write).is_some_and(|no| merged(earlier) == Some(no))
}

/// How a poll's journaled write ended, as its caller logs it.
#[derive(Debug, PartialEq)]
pub enum Wrote {
    /// Done: a comment posted names its id here.
    Done(String),
    /// Why it failed, as a line of the log ends.
    Failed(String),
    /// The site may have taken it. Never sent again on this answer: a read
    /// settles it first (#1754). The reason as `Failed` has it, and the row
    /// this very write left unknown: None when nothing was sent now.
    Unknown(String, Option<RowId>),
    /// Not made: an earlier write it waits for may still land.
    Held(Hold),
    /// Not made: the journal could not record it.
    Unrecorded,
}

/// The open row that holds a write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hold {
    pub row: u64,
    /// When the time of its call ended.
    pub ended: i64,
}

/// How a write of the ports ended (`Journal::send`).
#[derive(Debug, PartialEq)]
pub enum Journaled {
    /// The site's answer, and the row settled by it.
    Answered(Got<Receipt>),
    /// The site may have taken it: `Unavailable { sent: Maybe }` or an
    /// answer that could not be read. The row is left unknown, never sent
    /// again on it: the caller's read settles it with [`Journal::settle`].
    /// `ended` is when the time of its call ends ([`settle::ended`]), which
    /// the row keeps too.
    Unknown {
        answer: Outcome,
        row: RowId,
        ended: i64,
    },
    /// The site answered and the settle did not reach the store: the row
    /// stays open, and the poll's settle reads the site and takes it from
    /// there. The caller says what the answer was and raises nothing of it,
    /// so a fact is raised once, by the process that proved it, never by
    /// the answer and the later read both.
    AnsweredUnrecorded(Receipt),
    /// Not sent, and no row made: a write that sets the same state otherwise
    /// has an unknown end, and could land after this one, or an earlier merge
    /// of the same change has one. It waits until that row is settled, and
    /// the caller decides it again then.
    Held(Hold),
    /// Not made: the open rows could not be read, and one of them may be a
    /// write this one would undo.
    Unasked,
    /// Not sent: the journal could not record it.
    Unrecorded,
}

/// Why a write was held, as its caller logs it.
pub const HELD: &str = ": an earlier write that sets it otherwise may still land";

/// A row `Journal::send` left unknown. Only `send` makes one, and
/// [`Journal::settle`] takes it, so a row the site's answer settled is never
/// settled again, and an unknown row is settled once.
#[derive(Debug, PartialEq, Eq)]
pub struct RowId(String);

/// What the caller's read found of a write left unknown, by the settle rule
/// of its kind (the ports spec, "How a row left unknown is settled").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The write is there: the row is done.
    Landed,
    /// The close landed: the site's own time of it and the reason it
    /// holds, read while settling. None time where the site names none,
    /// and the raiser of `ticket.closed` then raises nothing, as at the
    /// send.
    Closed {
        at: Option<At>,
        reason: tehas_ports::CloseReason,
    },
    /// It is not: the row is closed as not sent, and the caller decides
    /// afresh from the same read. Nothing is replayed from the row.
    NotSent,
    /// An edit is not there, and the item is no more as it was when the edit
    /// was sent: somebody changed it. The row is closed as not sent, and the
    /// edit is never sent again over them.
    Changed,
    /// The change was merged at the row's head into another base than the row
    /// names. It may be the row's own merge.
    Elsewhere,
    /// A comment with the row's text is there, by an account that could be
    /// the factory's and that the site does not vouch for.
    Unvouched,
    /// The site has no item of the row's number, or shows it no more.
    Gone,
    /// A comment's item has more comments than a read takes.
    Crowded,
    /// No rule reads a write of the row's kind.
    NoRule,
}

impl Found {
    /// Why a whole read cannot settle the write, so that its row waits for a
    /// person: such a row is never closed on a guess, and its write not sent
    /// again. None for what settles it.
    pub fn for_person(&self) -> Option<&'static str> {
        match self {
            Found::Landed | Found::Closed { .. } | Found::NotSent | Found::Changed => None,
            Found::Elsewhere => Some("its change was merged into another base than it named"),
            Found::Unvouched => Some("a comment with the same text is there, by an account the site does not vouch for; look whether it is the factory's"),
            Found::Gone => Some("the site shows no item of that number"),
            Found::Crowded => Some("its item has more comments than a read takes"),
            Found::NoRule => Some("no read of this release tells of a write of its kind"),
        }
    }
}

/// The ports a journal's writes go through, and the reads that settle a
/// write the site may have taken ([`settle::read`]). The program's wiring
/// makes them.
pub struct Handles {
    pub writes: Box<dyn Writes>,
    pub tickets: Box<dyn Tickets>,
    /// Where a ticket is its own blueprint, its notes are the blueprint's
    /// comments.
    pub blueprints: Box<dyn Blueprints>,
    pub code_host: Box<dyn CodeHost>,
    /// The joined reads. The poll's queue read asks its board for the open
    /// work; a report that reads none still carries one, as the wiring makes
    /// all the handles together.
    pub board: Box<dyn Board>,
}

/// A write as its row keeps it: its bodies summed, so a row holds no text.
/// The poll's settle reads a row back as this, and a send asks for it by it.
pub fn kept(write: &Write) -> Got<Write> {
    write.summed(|text| Sha256::new(sha256(text)).ok())
}

/// The store's answer to one call, or its failure.
pub type Store<'a> = &'a mut dyn FnMut(&[&str]) -> Result<Value, Value>;

/// What one write goes by.
pub struct Journal<'a> {
    pub repo: &'a str,
    /// The read the action rests on.
    pub before: i64,
    /// The row every action names, from poll-begin; 0 until the first write
    /// begins it.
    pub poll_at: &'a mut i64,
    /// The store was asked for the row and gave no time for it.
    pub row_not_begun: &'a mut bool,
    /// The cycle whose action this is, its issue and attempt: a poll's settle
    /// leaves the action of a cycle whose lock is held.
    pub cycle: Option<(u64, u64)>,
    /// The login of the person whose session asked for this action. Its row
    /// says so, and then it is never the factory's own; None for the
    /// factory's.
    pub person: Option<&'a str>,
}

impl Journal<'_> {
    /// A write of the ports, journaled: recorded before it is sent, settled
    /// after. Its row keeps the write with its bodies summed, and `writes`
    /// is sent the write as given. A read-only writer is sent nothing and
    /// no row is recorded.
    ///
    /// The row settles by the answer: `ok`; `unknown` for one the site may
    /// have taken, `Unavailable { sent: Maybe }` (a time-out too) or an
    /// answer that could not be read (`Unread`), which a read settles next;
    /// `timed-out` for a time-out that sent nothing; `read-failed`, the 1.x
    /// word for a failed call, for every other error (`Refused`,
    /// `Conflict`, `NotFound`, `Spent`, ...).
    pub fn send(
        &mut self,
        store: Store,
        write: &Write,
        writes: &mut dyn Writes,
        files: &dyn Blobs,
    ) -> Journaled {
        self.send_on(store, None, write, writes, files)
    }

    /// `send`, for a write on a comment, which names no item of its own
    /// (`Write::EditComment`): its row is keyed by `item`, the item the
    /// comment is on. Any other write's row is keyed by the number it
    /// names, and `item` is not given for it.
    pub fn send_on(
        &mut self,
        store: Store,
        item: Option<u64>,
        write: &Write,
        writes: &mut dyn Writes,
        files: &dyn Blobs,
    ) -> Journaled {
        if writes.read_only() {
            let held = read_only::would(read_only::home().as_deref(), write.kind());
            return Journaled::Answered(Err(held));
        }
        let row = match kept(write) {
            Ok(row) => row,
            Err(o) => return Journaled::Answered(Err(o)),
        };
        // Before the open rows are asked for: a store that begins no row makes
        // no write, whatever they say.
        if !self.begun(store) {
            return Journaled::Unrecorded;
        }
        if row.sets_state() || row.edits() || merged(&row).is_some() {
            match self.held(store, &row) {
                Some(None) => {}
                Some(Some(hold)) => return Journaled::Held(hold),
                None => return Journaled::Unasked,
            }
        }
        let Ok(row) = serde_json::to_string(&row) else {
            return Journaled::Unrecorded;
        };
        let mut call = json!({"repo": self.repo});
        if let Some((n, attempt)) = self.cycle {
            call["cycle"] = json!({"issue": n, "attempt": attempt});
        }
        if let Some(login) = self.person {
            call["person"] = json!(login);
        }
        let item = item
            .filter(|_| matches!(write, Write::EditComment { .. }))
            .map(|n| n.to_string());
        let mut what = vec!["--write", row.as_str()];
        if let Some(n) = &item {
            what.extend(["--issue", n.as_str()]);
        }
        let Some(id) = self.intend(store, &call.to_string(), &what) else {
            return Journaled::Unrecorded;
        };
        let answer = writes.send(write, files);
        let result = match &answer {
            Ok(_) => "ok",
            // Before the time-out: one that may have been sent is unknown.
            Err(Outcome::Unavailable {
                sent: Sent::Maybe, ..
            }) => "unknown",
            Err(Outcome::Unavailable {
                why: Passing::Timeout,
                ..
            }) => "timed-out",
            Err(Outcome::Unread(_)) => "unknown",
            Err(
                Outcome::Unavailable { .. }
                | Outcome::NotFound
                | Outcome::Conflict(_)
                | Outcome::Refused(_)
                | Outcome::Forbidden
                | Outcome::SignedOut
                | Outcome::Spent { .. },
            ) => "read-failed",
        };
        let mut end = vec!["journal-settle", "--action", &id, "--result", result];
        let lost = match &answer {
            Err(answer) if result == "unknown" => {
                let ended = settle::ended(answer, crate::time::now());
                Some((ended, settle::evidence(ended)))
            }
            _ => None,
        };
        if let Some((_, evidence)) = &lost {
            end.extend(["--evidence", evidence.as_str()]);
        }
        let recorded = store(&end).is_ok();
        match (answer, lost) {
            (Err(answer), Some((ended, _))) => Journaled::Unknown {
                answer,
                row: RowId(id),
                ended,
            },
            // An answer the store did not take leaves the row open: the
            // poll's settle reads the site and raises the fact, once. The
            // answer itself raises nothing here.
            (Ok(receipt), _) if !recorded => Journaled::AnsweredUnrecorded(receipt),
            (answer, _) => Journaled::Answered(answer),
        }
    }

    /// The open row that holds `write` ([`waits_for`]). One that was never
    /// attempted cannot, nor one of another project. None when the journal
    /// could not be read.
    fn held(&self, store: Store, write: &Write) -> Option<Option<Hold>> {
        let open = store(&["journal-open"]).ok()?;
        let rows = open.get("actions").and_then(Value::as_array)?;
        let earlier = rows.iter().find(|a| {
            a.get("state").and_then(Value::as_str) != Some("intended")
                && a.pointer("/args/repo").and_then(Value::as_str) == Some(self.repo)
                && a.pointer("/args/write")
                    .and_then(|w| serde_json::from_value::<Write>(w.clone()).ok())
                    .is_some_and(|earlier| waits_for(write, &earlier))
        });
        Some(earlier.map(|a| {
            let said = a.pointer("/evidence/ended").and_then(Value::as_i64);
            let attempted = a.get("attempted_at").and_then(Value::as_i64);
            Hold {
                row: a.get("id").and_then(Value::as_u64).unwrap_or_default(),
                ended: settle::ended_of(attempted.unwrap_or_default(), said),
            }
        }))
    }

    /// Settles a row `send` left unknown from the caller's read. A read that
    /// failed settles nothing: the row stays unknown for the next read, and
    /// the poll's settle leaves a row of the ports open until it reads them.
    /// False when the store did not take it: the row stays as it was.
    pub fn settle(store: Store, row: RowId, found: Found) -> bool {
        let RowId(id) = row;
        let end: &[&str] = match found {
            Found::Landed | Found::Closed { .. } => &["--result", "ok"],
            Found::NotSent | Found::Changed => &["--abandoned"],
            Found::Elsewhere | Found::Unvouched | Found::Gone | Found::Crowded | Found::NoRule => {
                return false
            }
        };
        let mut asked = vec!["journal-settle", "--action", &id];
        asked.extend_from_slice(end);
        store(&asked).is_ok()
    }

    /// Whether the row every action names stands. The first write asks for
    /// it. A store that cannot begin it records, and so makes, no write: an
    /// answer with no time of its own is refused the same way, since 0 is no
    /// row. Every write asks again while no row stands.
    fn begun(&mut self, store: Store) -> bool {
        if *self.poll_at != 0 {
            return true;
        }
        let Ok(v) = store(&["poll-begin"]) else {
            return false;
        };
        match v.get("at").and_then(Value::as_i64) {
            Some(at) if at > 0 => {
                *self.poll_at = at;
                true
            }
            _ => {
                *self.row_not_begun = true;
                false
            }
        }
    }

    /// Records one action as intended, then attempted, and answers its id.
    /// `what` names the write to the store, `call` is its --args. None: not
    /// recorded, so not made.
    fn intend(&self, store: Store, call: &str, what: &[&str]) -> Option<String> {
        let (poll, before) = (self.poll_at.to_string(), self.before.to_string());
        let mut asked = vec!["journal-record", "--poll", &poll];
        asked.extend_from_slice(what);
        asked.extend(["--args", call, "--before", &before]);
        let id = store(&asked)
            .ok()?
            .get("action")
            .and_then(Value::as_i64)?
            .to_string();
        store(&["journal-attempt", "--action", &id]).ok()?;
        Some(id)
    }
}

/// The body of a 1.x row's call of gh by its sum and length, as the row
/// keeps it. Given as JSON (--input -), the body is its field: the text
/// GitHub keeps. A poll that looks for a 1.x row of a write of the ports
/// compares this.
pub fn summed(args: &[String], input: Option<&str>) -> Option<Value> {
    let json = args.iter().any(|a| a == "--input");
    let field = input
        .filter(|_| json)
        .and_then(|b| serde_json::from_str::<Value>(b).ok())
        .and_then(|v| v.get("body").and_then(Value::as_str).map(str::to_string));
    field
        .as_deref()
        .or(input)
        .map(|b| json!({"sha256": sha256(b), "bytes": b.len()}))
}

/// The sha-256 of a text, in lower-case hex.
fn sha256(text: &str) -> String {
    crate::sum::sha256_hex(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_ports::{Body, NoBlobs, Passing, Refusal, Sent, Sha256, Sum, TicketKey, Unread};

    fn journal<'a>(
        poll_at: &'a mut i64,
        begun: &'a mut bool,
        cycle: Option<(u64, u64)>,
    ) -> Journal<'a> {
        Journal {
            repo: "a/b",
            before: 5,
            poll_at,
            row_not_begun: begun,
            cycle,
            person: None,
        }
    }

    /// A store that takes everything and keeps what it was asked.
    fn taken(asked: &mut Vec<Vec<String>>, a: &[&str]) -> Result<Value, Value> {
        asked.push(a.iter().map(|s| s.to_string()).collect());
        Ok(match a[0] {
            "poll-begin" => json!({"at": 100}),
            "journal-record" => json!({"action": 7}),
            "journal-open" => json!({"actions": []}),
            _ => json!({}),
        })
    }

    /// A body given as JSON (`--input -`) is summed by its field, the text
    /// GitHub keeps, as a 1.x row of it was.
    #[test]
    fn a_body_given_as_json_is_summed_by_its_field() {
        let args = vec!["--input".to_string(), "-".to_string()];
        let sum = summed(&args, Some(r#"{"body":"text"}"#)).unwrap();
        assert_eq!(sum["bytes"], json!(4));
        assert_eq!(summed(&[], Some("text")), Some(sum));
    }

    /// A `Writes` that answers from a script and keeps what it was sent.
    struct Script {
        answers: Vec<Got<Receipt>>,
        sent: Vec<Write>,
        read_only: bool,
    }

    impl Writes for Script {
        fn send(&mut self, w: &Write, _: &dyn Blobs) -> Got<Receipt> {
            self.sent.push(w.clone());
            self.answers.remove(0)
        }
        fn read_only(&self) -> bool {
            self.read_only
        }
    }

    fn script(answers: Vec<Got<Receipt>>) -> Script {
        Script {
            answers,
            sent: vec![],
            read_only: false,
        }
    }

    fn note() -> Write {
        Write::TicketNote {
            ticket: TicketKey::Number(std::num::NonZeroU64::new(7).unwrap()),
            body: Body::Text("text".into()),
            markers: vec![],
        }
    }

    /// The flag's value in a store call.
    fn flag<'a>(call: &'a [String], name: &str) -> &'a str {
        let i = call.iter().position(|a| a == name).unwrap();
        &call[i + 1]
    }

    /// A comment's edit names no item: its row is keyed by the item its
    /// caller gives. Any other write's row is keyed by its own number, and
    /// the item given is not passed on.
    #[test]
    fn a_comments_edit_is_recorded_on_the_item_given_and_no_other_write_is() {
        let edit = Write::EditComment {
            id: tehas_ports::CommentId::new("2101"),
            body: Body::Text("text".into()),
            markers: tehas_ports::MarkerEdit::default(),
            since: tehas_ports::Revision::new("r1"),
        };
        for (write, issue) in [(edit, Some("21")), (note(), None)] {
            let (mut at, mut no_row, mut asked) = (0, false, vec![]);
            let mut j = journal(&mut at, &mut no_row, None);
            let mut w = script(vec![Ok(Receipt::Done)]);
            j.send_on(
                &mut |a| taken(&mut asked, a),
                Some(21),
                &write,
                &mut w,
                &NoBlobs,
            );
            let record = asked.iter().find(|a| a[0] == "journal-record").unwrap();
            let at = record.iter().position(|a| a == "--issue");
            assert_eq!(at.map(|i| record[i + 1].as_str()), issue, "{record:?}");
        }
    }

    /// T4.4: a write of the ports goes the journal's way: begin, record,
    /// attempt, send, settle. The site is sent the text, the row keeps its
    /// sum.
    #[test]
    fn a_sent_write_goes_begin_record_attempt_send_settle() {
        let (mut at, mut no_row, mut asked) = (0, false, vec![]);
        let mut j = journal(&mut at, &mut no_row, Some((7, 2)));
        let mut w = script(vec![Ok(Receipt::Done)]);
        let got = j.send(&mut |a| taken(&mut asked, a), &note(), &mut w, &NoBlobs);
        assert_eq!(got, Journaled::Answered(Ok(Receipt::Done)));
        let verbs: Vec<&str> = asked.iter().map(|a| a[0].as_str()).collect();
        assert_eq!(
            verbs,
            [
                "poll-begin",
                "journal-record",
                "journal-attempt",
                "journal-settle"
            ]
        );
        assert_eq!(w.sent, [note()]);
        let record = &asked[1];
        let args: Value = serde_json::from_str(flag(record, "--args")).unwrap();
        assert_eq!(
            args,
            json!({"repo": "a/b", "cycle": {"issue": 7, "attempt": 2}})
        );
        let row: Write = serde_json::from_str(flag(record, "--write")).unwrap();
        let sum = Sum {
            sha256: Sha256::new("982d9e3eb996f559e633f4d194def3761d909f5a3b647d1a851fead67c32c9d1")
                .unwrap(),
            len: 4,
        };
        assert!(matches!(row, Write::TicketNote { body: Body::Summed(s), .. } if s == sum));
        assert!(!record.iter().any(|a| a == "--kind" || a == "--issue"));
        assert_eq!(flag(record, "--poll"), "100");
        assert_eq!(flag(record, "--before"), "5");
        assert_eq!(flag(&asked[3], "--result"), "ok");
    }

    /// A merge that names the change's branch, still standing, is settled done, and
    /// its caller hears the branch, though the store did not take the
    /// settle.
    #[test]
    fn a_merge_that_names_the_changes_branch_is_done_and_its_caller_hears_it() {
        let merge = Write::MergeAs {
            no: ChangeNo::new(50).unwrap(),
            head: tehas_ports::CommitId::new("a".repeat(40)).unwrap(),
            base: tehas_ports::Branch::new("main").unwrap(),
            how: tehas_ports::MergeHow::Squash,
            subject: None,
            drop_head: true,
        };
        let work = Receipt::Merged(tehas_ports::Branch::new("work").ok());
        for settles in [true, false] {
            let (mut at, mut no_row, mut asked) = (0, false, vec![]);
            let mut j = journal(&mut at, &mut no_row, None);
            let mut w = script(vec![Ok(work.clone())]);
            let got = j.send(
                &mut |a| {
                    let answer = taken(&mut asked, a);
                    if a[0] == "journal-settle" && !settles {
                        return Err(json!({"error": "busy"}));
                    }
                    answer
                },
                &merge,
                &mut w,
                &NoBlobs,
            );
            let want = if settles {
                Journaled::Answered(Ok(work.clone()))
            } else {
                Journaled::AnsweredUnrecorded(work.clone())
            };
            assert_eq!(got, want);
            assert_eq!(w.sent, std::slice::from_ref(&merge), "sent once");
            let settle = asked.iter().find(|a| a[0] == "journal-settle").unwrap();
            assert_eq!(flag(settle, "--result"), "ok");
        }
    }

    fn running(n: u64, on: bool) -> Write {
        let ticket = TicketKey::Number(std::num::NonZeroU64::new(n).unwrap());
        let mark = tehas_ports::Mark::State(tehas_ports::State::Running);
        match on {
            true => Write::Mark { ticket, mark },
            false => Write::Unmark { ticket, mark },
        }
    }

    /// What `write` comes to, and how often it is sent, while the journal
    /// answers the JSON `open` for its open rows, or fails for None.
    fn beside(open: Option<&str>, write: &Write) -> (Journaled, usize) {
        let (mut at, mut no_row, mut asked) = (9, false, vec![]);
        let mut j = journal(&mut at, &mut no_row, None);
        let mut w = script(vec![Ok(Receipt::Done)]);
        let mut store = |a: &[&str]| match a[0] {
            "journal-open" => open
                .map(|o| serde_json::from_str(o).unwrap())
                .ok_or(json!({"failed": true})),
            _ => taken(&mut asked, a),
        };
        let got = j.send(&mut store, write, &mut w, &NoBlobs);
        (got, w.sent.len())
    }

    /// A mark whose answer was lost may still land: the take-off of that
    /// mark waits for its row. The same mark goes again at once, and so do
    /// a write of another ticket and one that sets no state.
    #[test]
    fn a_write_waits_for_an_open_one_that_sets_the_same_state_otherwise() {
        let row = |state: &str, repo: &str| {
            let write = running(7, true);
            json!({"actions": [
                {"id": 3, "state": state, "args": {"repo": repo, "write": write},
                 "attempted_at": 90, "evidence": {"ended": 100}},
            ]})
            .to_string()
        };
        let done = || (Journaled::Answered(Ok(Receipt::Done)), 1);
        for state in ["unknown", "attempted"] {
            let held = || Journaled::Held(Hold { row: 3, ended: 100 });
            let open = row(state, "a/b");
            let sent = |w: &Write| beside(Some(&open), w);
            assert_eq!(sent(&running(7, false)), (held(), 0));
            assert_eq!(sent(&running(7, true)), done());
            assert_eq!(sent(&running(8, false)), done());
            assert_eq!(sent(&note()), done());
        }
        for open in [row("intended", "a/b"), row("unknown", "a/c")] {
            assert_eq!(beside(Some(&open), &running(7, false)), done());
        }
    }

    /// An edit waits for any open edit of its item, whatever their texts and
    /// revisions: the earlier one could land over it, or over a person's text
    /// it was made from.
    #[test]
    fn an_edit_waits_for_an_open_edit_of_the_same_item() {
        let edit = |n: u64, text: &str, since: &str| Write::EditTicket {
            ticket: TicketKey::Number(std::num::NonZeroU64::new(n).unwrap()),
            title: None,
            text: Some(Body::Text(text.to_string())),
            markers: tehas_ports::MarkerEdit::default(),
            since: tehas_ports::Revision::new(since),
        };
        let open = json!({"actions": [
            {"id": 3, "state": "unknown", "attempted_at": 90,
             "args": {"repo": "a/b", "write": kept(&edit(7, "One.", "1")).unwrap()}},
        ]})
        .to_string();
        let hold = Hold { row: 3, ended: 150 };
        for next in [edit(7, "One.", "2"), edit(7, "Two.", "1")] {
            let (got, sent) = beside(Some(&open), &next);
            assert_eq!((got, sent), (Journaled::Held(hold.clone()), 0));
        }
        assert_eq!(beside(Some(&open), &edit(8, "One.", "1")).1, 1);
        assert_eq!(beside(None, &edit(7, "One.", "2")), (Journaled::Unasked, 0));
    }

    fn merge_as(no: u64, head: &str) -> Write {
        Write::MergeAs {
            no: ChangeNo::new(no).unwrap(),
            head: tehas_ports::CommitId::new(head.repeat(40)).unwrap(),
            base: tehas_ports::Branch::new("main").unwrap(),
            how: tehas_ports::MergeHow::Squash,
            subject: None,
            drop_head: true,
        }
    }

    fn merge(no: u64, head: &str) -> Write {
        Write::Merge {
            no: ChangeNo::new(no).unwrap(),
            head: tehas_ports::CommitId::new(head.repeat(40)).unwrap(),
            how: tehas_ports::MergeHow::Squash,
        }
    }

    /// A merge waits for an open merge of the same change, in either form and
    /// at any head, and goes once that row is closed. A row never attempted,
    /// one of another change or project, and a write of another kind hold
    /// none. While the open rows cannot be read no merge is sent.
    #[test]
    fn a_merge_waits_for_an_open_merge_of_the_same_change() {
        let open = |state: &str, repo: &str, write: &Write| {
            json!({"actions": [
                {"id": 3, "state": state, "args": {"repo": repo, "write": write},
                 "attempted_at": 90, "evidence": {"ended": 100}},
            ]})
            .to_string()
        };
        let held = || (Journaled::Held(Hold { row: 3, ended: 100 }), 0);
        let done = || (Journaled::Answered(Ok(Receipt::Done)), 1);
        for earlier in [merge(50, "a"), merge_as(50, "a")] {
            for next in [
                merge(50, "a"),
                merge_as(50, "a"),
                merge(50, "b"),
                merge_as(50, "b"),
            ] {
                for state in ["attempted", "unknown"] {
                    let open = open(state, "a/b", &earlier);
                    assert_eq!(beside(Some(&open), &next), held(), "{state} {next:?}");
                }
                for open in [
                    open("intended", "a/b", &earlier),
                    open("unknown", "a/c", &earlier),
                    json!({"actions": []}).to_string(),
                ] {
                    assert_eq!(beside(Some(&open), &next), done(), "{open} {next:?}");
                }
                assert_eq!(beside(None, &next), (Journaled::Unasked, 0));
            }
            let open = open("unknown", "a/b", &earlier);
            assert_eq!(beside(Some(&open), &merge(51, "a")), done());
            assert_eq!(beside(Some(&open), &note()), done());
            let draft = Write::SetDraft {
                no: ChangeNo::new(50).unwrap(),
                draft: true,
            };
            assert_eq!(beside(Some(&open), &draft), done());
        }
    }

    /// The row of a write a person's session asked for names that person and
    /// no cycle; one of the factory's own names no person.
    #[test]
    fn a_row_says_that_a_persons_session_asked() {
        for (person, want) in [
            (Some("alice"), json!({"repo": "a/b", "person": "alice"})),
            (None, json!({"repo": "a/b"})),
        ] {
            let (mut at, mut no_row, mut asked) = (0, false, vec![]);
            let mut j = journal(&mut at, &mut no_row, None);
            j.person = person;
            let mut w = script(vec![Ok(Receipt::Done)]);
            j.send(
                &mut |a| taken(&mut asked, a),
                &merge(50, "a"),
                &mut w,
                &NoBlobs,
            );
            let record = asked.iter().find(|a| a[0] == "journal-record").unwrap();
            let args: Value = serde_json::from_str(flag(record, "--args")).unwrap();
            assert_eq!(args, want);
        }
    }

    /// A journal that does not say what is open holds a write of a state.
    #[test]
    fn a_state_is_not_written_beside_a_journal_that_cannot_be_read() {
        for open in [None, Some("{}")] {
            let got = beside(open, &running(7, false));
            assert_eq!(got, (Journaled::Unasked, 0));
            assert_eq!(beside(open, &note()).1, 1);
        }
    }

    /// The settle each answer of the site is given, and the caller hears
    /// the answer itself. An answer that may have landed stays unknown,
    /// whether it timed out or could not be read.
    #[test]
    fn each_answer_settles_by_its_outcome() {
        let maybe = Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe,
        };
        let late = Outcome::Unavailable {
            why: Passing::Timeout,
            sent: Sent::No,
        };
        let late_maybe = Outcome::Unavailable {
            why: Passing::Timeout,
            sent: Sent::Maybe,
        };
        let down = Outcome::Unavailable {
            why: Passing::Unreachable,
            sent: Sent::No,
        };
        for (answer, result) in [
            (Ok(Receipt::Done), "ok"),
            (Err(maybe), "unknown"),
            (Err(late_maybe), "unknown"),
            (Err(Outcome::Unread(Unread::Malformed)), "unknown"),
            (Err(Outcome::Unread(Unread::Inconsistent)), "unknown"),
            (Err(late), "timed-out"),
            (Err(down), "read-failed"),
            (Err(Outcome::NotFound), "read-failed"),
        ] {
            let (mut at, mut no_row, mut asked) = (9, false, vec![]);
            let mut j = journal(&mut at, &mut no_row, None);
            let mut w = script(vec![answer.clone()]);
            let got = j.send(&mut |a| taken(&mut asked, a), &note(), &mut w, &NoBlobs);
            let settle = asked.iter().find(|a| a[0] == "journal-settle").unwrap();
            assert_eq!(flag(settle, "--result"), result);
            match (answer, got) {
                (
                    Err(answer),
                    Journaled::Unknown {
                        answer: got,
                        row,
                        ended,
                    },
                ) => {
                    assert_eq!(result, "unknown");
                    assert_eq!((got, row), (answer, RowId("7".into())));
                    // The row keeps when its call ends.
                    let kept: Value = serde_json::from_str(flag(settle, "--evidence")).unwrap();
                    assert_eq!(kept, json!({ "ended": ended }));
                }
                (answer, got) => {
                    assert_ne!(result, "unknown");
                    assert!(!settle.iter().any(|a| a == "--evidence"), "{settle:?}");
                    assert_eq!(got, Journaled::Answered(answer));
                }
            }
        }
    }

    /// The caller's read settles the row the site's answer left unknown:
    /// done when the write is there, abandoned when it is not, and the
    /// row's own id is named.
    #[test]
    fn a_row_left_unknown_is_settled_by_the_callers_read() {
        let maybe = Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe,
        };
        for (found, end) in [
            (Found::Landed, vec!["--result", "ok"]),
            (Found::NotSent, vec!["--abandoned"]),
        ] {
            let (mut at, mut no_row, mut asked) = (9, false, vec![]);
            let mut j = journal(&mut at, &mut no_row, Some((7, 1)));
            let mut w = script(vec![Err(maybe.clone())]);
            let got = j.send(&mut |a| taken(&mut asked, a), &note(), &mut w, &NoBlobs);
            let Journaled::Unknown { row, .. } = got else {
                panic!("{got:?}");
            };
            assert!(Journal::settle(&mut |a| taken(&mut asked, a), row, found));
            let last = asked.last().unwrap();
            let mut want = vec!["journal-settle", "--action", "7"];
            want.extend(end);
            assert_eq!(last, &want);
            // The send's own settle left it unknown first.
            let settles: Vec<_> = asked.iter().filter(|a| a[0] == "journal-settle").collect();
            assert_eq!(settles.len(), 2);
            assert_eq!(flag(settles[0], "--result"), "unknown");
        }
    }

    /// A row the site's answer settled gives the caller no id, so nothing
    /// settles it again; a store that refuses a settle is the caller's to
    /// hear.
    #[test]
    fn only_a_row_left_unknown_can_be_settled_again() {
        for answer in [Ok(Receipt::Done), Err(Outcome::Refused(Refusal::Invalid))] {
            let (mut at, mut no_row, mut asked) = (9, false, vec![]);
            let mut j = journal(&mut at, &mut no_row, None);
            let mut w = script(vec![answer.clone()]);
            let got = j.send(&mut |a| taken(&mut asked, a), &note(), &mut w, &NoBlobs);
            assert_eq!(got, Journaled::Answered(answer));
        }
        let refused = Journal::settle(
            &mut |_| Err(json!({"refused": "is settled already (done)"})),
            RowId("4".into()),
            Found::Landed,
        );
        assert!(!refused);
    }

    /// A write the site answered and the store's settle did not reach it:
    /// `send` gives the caller the answer as `AnsweredUnrecorded`, with the
    /// receipt and no row id, so the row stays open for the settle's read
    /// and nothing settles it from here.
    #[test]
    fn an_answer_the_store_did_not_take_is_answered_unrecorded() {
        let (mut at, mut no_row, mut asked) = (9, false, vec![]);
        let mut j = journal(&mut at, &mut no_row, None);
        let mut w = script(vec![Ok(Receipt::Done)]);
        let mut store = |a: &[&str]| -> Result<Value, Value> {
            if a[0] == "journal-settle" {
                asked.push(a.iter().map(|s| s.to_string()).collect());
                return Err(json!({"failed": true}));
            }
            taken(&mut asked, a)
        };
        let got = j.send(&mut store, &note(), &mut w, &NoBlobs);
        assert_eq!(got, Journaled::AnsweredUnrecorded(Receipt::Done));
        let settles: Vec<_> = asked.iter().filter(|a| a[0] == "journal-settle").collect();
        assert_eq!(settles.len(), 1, "the settle was asked once and failed");
    }

    #[test]
    fn a_write_the_journal_cannot_record_is_not_sent() {
        let (mut at, mut no_row) = (9, false);
        let mut j = journal(&mut at, &mut no_row, None);
        let mut w = script(vec![]);
        let got = j.send(
            &mut |_| Err(json!({"failed": true})),
            &note(),
            &mut w,
            &NoBlobs,
        );
        assert_eq!(got, Journaled::Unrecorded);
        assert!(w.sent.is_empty());
    }

    /// A read-only host records no row and sends nothing, and keeps the
    /// write it did not make in its log, as `read_only::refuse` does.
    #[test]
    fn a_read_only_writer_is_refused_with_no_row() {
        let home = std::env::temp_dir().join(format!("tehas-send-ro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        read_only::TEST_HOME.with(|t| *t.borrow_mut() = Some(home.clone()));
        let (mut at, mut no_row, mut asked) = (0, false, vec![]);
        let mut j = journal(&mut at, &mut no_row, None);
        let mut w = script(vec![]);
        w.read_only = true;
        let got = j.send(&mut |a| taken(&mut asked, a), &note(), &mut w, &NoBlobs);
        assert_eq!(
            got,
            Journaled::Answered(Err(Outcome::Refused(Refusal::ReadOnly)))
        );
        assert!(asked.is_empty());
        assert!(w.sent.is_empty());
        read_only::TEST_HOME.with(|t| *t.borrow_mut() = None);
        let log = std::fs::read_to_string(read_only::log_path(&home)).unwrap();
        assert!(
            log.ends_with("\tread-only: would send TicketNote\n"),
            "{log}"
        );
        let _ = std::fs::remove_dir_all(&home);
    }
}
