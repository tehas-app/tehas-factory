//! A person's own settle of an action of the journal, `journal-settle
//! --action N --made` or `--not-made`: for a write whose answer was lost and
//! that no read can settle, as the poll's log says of it.
//!
//! It refuses whatever the program can still settle itself, each with one
//! line that says why and when to ask again, and changes nothing then. The
//! poll's lock, and the lock of the action's cycle, are held from the look
//! through the write.
//!
//! What the person says is kept with the action, and the next poll settles it
//! by that: only the poll that settles a write knows not to send it again.
//! Until then the other word takes its place: the last one typed stands. An
//! action that keeps no write, as 1.x wrote them, is settled at once, and
//! keeps the word it was given.

use crate::verbs::{self, refuse, Fail, Q};
use rusqlite::{params, OptionalExtension};
use serde_json::Value;
use std::path::Path;
use tehas_core::cycle_notes::Note;
use tehas_core::home::{Home, State};
use tehas_core::journal::settle::{ended_of, Settles};
use tehas_core::lock::{try_lock, Held};

/// What of one action decides whether a person may settle it.
struct Row {
    state: String,
    issue: i64,
    attempted: i64,
    args: Value,
    evidence: Value,
}

fn row(c: &rusqlite::Connection, id: i64) -> Result<Row, Fail> {
    let json = |t: Option<String>| {
        t.and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null)
    };
    c.query_row(
        "SELECT state, issue, coalesce(attempted_at, 0), args_json, evidence_json FROM actions WHERE id = ?1",
        [id],
        |r| {
            Ok(Row {
                state: r.get(0)?,
                issue: r.get(1)?,
                attempted: r.get(2)?,
                args: json(r.get(3)?),
                evidence: json(r.get(4)?),
            })
        },
    )
    .optional()
    .q()?
    .ok_or_else(|| refuse("action", id, "is not on record: look at the number again"))
}

/// What a person said of it: `made` or `not-made`.
fn word(row: &Row) -> Option<&str> {
    row.evidence.get("person").and_then(Value::as_str)
}

/// The word, as a line says it.
fn plain(word: &str) -> &str {
    match word {
        "not-made" => "not made",
        w => w,
    }
}

/// Whether the action is one whose answer was lost.
fn lost(id: i64, row: &Row) -> Result<(), Fail> {
    let done = match (row.state.as_str(), word(row)) {
        ("attempted" | "unknown", _) => return Ok(()),
        ("intended", _) => "was never sent, so nothing was made; the next poll closes it".into(),
        (_, Some(said)) if row.args.get("write").is_none() => format!(
            "keeps no write, so it was closed at once as {}, and that stands",
            plain(said)
        ),
        (_, Some(said)) => format!(
            "is settled: a poll has acted already on your word that it was {}, so it cannot be changed",
            plain(said)
        ),
        (was, None) => format!("is settled already ({was}); there is nothing left to do"),
    };
    Err(refuse("action", id, &done))
}

/// How long one command waits for another to end.
const TURN: std::time::Duration = std::time::Duration::from_secs(10);

/// This command's turn among those typed at the same time.
fn turn(home: &Path, id: i64) -> Result<Held, Fail> {
    let path = Home::new(home).state(State::ByHandLock);
    let until = std::time::Instant::now() + TURN;
    let why = loop {
        match try_lock(&path) {
            Ok(Some(held)) => return Ok(held),
            Ok(None) if std::time::Instant::now() < until => {
                std::thread::sleep(std::time::Duration::from_millis(50))
            }
            Ok(None) => {
                break format!(
                    "another such command has run for {} seconds, and nothing was changed; ask again when it has ended",
                    TURN.as_secs()
                )
            }
            Err(why) => break format!("a lock could not be looked at ({why})"),
        }
    };
    Err(refuse(
        "action",
        id,
        &format!("cannot be settled now: {why}"),
    ))
}

/// The lock at `path`, held; None where there is no such file.
fn hold(id: i64, path: &Path, who: &str, back: &str) -> Result<Option<Held>, Fail> {
    if !path.exists() {
        return Ok(None);
    }
    match try_lock(path) {
        Ok(Some(held)) => Ok(Some(held)),
        Ok(None) => Err(refuse(
            "action",
            id,
            &format!("cannot be settled now: {who} is running; ask again when it has ended{back}"),
        )),
        Err(why) => Err(refuse(
            "action",
            id,
            &format!("cannot be settled now: a lock could not be looked at ({why})"),
        )),
    }
}

/// The settle of action `id`, whose answer is a plain line: a person reads it.
pub fn settle(home: &Path, id: i64, made: bool, now: i64) -> Result<String, Fail> {
    let seen = verbs::look(home, |c| row(c, id))?;
    lost(id, &seen)?;
    let at = Home::new(home);
    let of = seen.args.pointer("/cycle/issue").and_then(Value::as_i64);
    let mut held = vec![Some(turn(home, id)?)];
    for n in [Some(seen.issue), of.filter(|n| *n != seen.issue)] {
        let Some(n) = n else { continue };
        let lock = at.cycle_note(n, Note::Lock);
        held.push(hold(id, &lock, &format!("the cycle of #{n}"), "")?);
    }
    let lock = at.state(State::DispatchLock);
    held.push(hold(id, &lock, "a poll", ", in a minute or so")?);
    let was = verbs::write(home, |c| {
        // Read again under the locks: a poll may have settled it before them.
        let row = row(c, id)?;
        lost(id, &row)?;
        let said = row.evidence.get("ended").and_then(Value::as_i64);
        let ended = ended_of(row.attempted, said);
        let from = Settles::of(ended, tehas_core::sandbox::settle_seconds()).from();
        let was = word(&row).map(str::to_string);
        let marked = was.is_some() || row.evidence.get("person") == Some(&Value::Bool(true));
        // A marked row whose call ends later than now was made by a clock
        // that was ahead; the poll that marked it waited its settle time.
        if now < from && !(marked && ended > now) {
            return Err(refuse(
                "action",
                id,
                &format!(
                    "may still land until {}; ask again after that",
                    tehas_core::time::iso(from)
                ),
            ));
        }
        // A row of 1.x keeps no write, so no poll can read for it.
        let written = row.args.get("write").is_some();
        if written && !marked {
            return Err(refuse(
                "action",
                id,
                "can still be settled by a poll, which reads the code host for it; ask again only when the poll's log says that it waits for a person",
            ));
        }
        let word = if made { "made" } else { "not-made" };
        if was.as_deref() == Some(word) {
            return Ok(was);
        }
        // The poll reads no row that lacks its number or its time.
        if written && row.issue > 0 && row.attempted > 0 {
            c.execute(
                "UPDATE actions SET evidence_json = json_set(evidence_json, '$.person', ?2) WHERE id = ?1",
                params![id, word],
            )
            .q()?;
        } else {
            let (to, result) = match made {
                true => ("done", Some("ok")),
                false => ("abandoned", None),
            };
            c.execute(
                "UPDATE actions SET state = ?2, settled_at = ?3, result = ?4,
                   evidence_json = json_set(CASE WHEN json_valid(evidence_json) THEN evidence_json ELSE '{}' END,
                                            '$.person', ?5)
                 WHERE id = ?1",
                params![id, to, now, result, word],
            )
            .q()?;
        }
        c.execute(
            "INSERT INTO journal (action, at, step, detail) VALUES (?1, ?2, 'settle', ?3)",
            params![id, now, format!("{word}, by hand")],
        )
        .q()?;
        Ok(was)
    })?;
    drop(held);
    let now_is = if made { "made" } else { "not made" };
    let is = match was.as_deref().map(plain) {
        Some(was) if was == now_is => {
            format!("is on record as {now_is} already; nothing was changed")
        }
        Some(was) => format!("is changed from {was} to {now_is}"),
        None => format!("is on record as {now_is}"),
    };
    let next = match (made, seen.args.get("write").is_some() && seen.issue > 0 && seen.attempted > 0) {
        (_, false) => "It is closed now, and that cannot be changed.",
        (true, _) => "Nothing was sent now. The next poll closes it and does not send it again; until then --not-made takes this back.",
        (false, _) => "Nothing was sent now. The next poll sends it again if it still wants the write; until then --made takes this back.",
    };
    Ok(format!("action {id} {is}. {next}"))
}

#[cfg(test)]
mod tests {
    use crate::verbs_tests::*;
    use serde_json::json;
    use std::path::Path;
    use tehas_core::cycle_notes::Note;
    use tehas_core::home::{Home, State};

    const NOW: i64 = 100_000;

    /// An open merge of change 9, attempted at `at` and lost, its row marked
    /// for a person when `marked`.
    fn lost(home: &Path, at: i64, marked: bool) {
        ok_at(home, at, &["poll-begin"]);
        let write = serde_json::to_string(&tehas_ports::Write::MergeAs {
            no: tehas_ports::ChangeNo::new(9).unwrap(),
            head: tehas_ports::CommitId::new("a".repeat(40)).unwrap(),
            base: tehas_ports::Branch::new("main").unwrap(),
            how: tehas_ports::MergeHow::Squash,
            subject: None,
            drop_head: false,
        })
        .unwrap();
        let (poll, args) = (at.to_string(), r#"{"repo":"a/b","cycle":{"issue":7}}"#);
        ok_at(
            home,
            at,
            &[
                "journal-record",
                "--poll",
                &poll,
                "--write",
                &write,
                "--args",
                args,
                "--before",
                &poll,
            ],
        );
        ok_at(home, at, &["journal-attempt", "--action", "1"]);
        ok_at(
            home,
            at,
            &["journal-settle", "--action", "1", "--result", "unknown"],
        );
        if marked {
            ok_at(
                home,
                at,
                &["journal-settle", "--action", "1", "--for-person"],
            );
        }
    }

    fn by_hand(home: &Path, id: &str, how: &str) -> Result<String, (u8, String)> {
        let args = ["journal-settle", "--action", id, how].map(String::from);
        let call = crate::verbs::parse(&args).unwrap().unwrap();
        crate::execute(home, &crate::Verb::Record(call), NOW)
    }

    /// Both ways are refused with one line that holds `why`, and the row is
    /// as it was.
    fn refused(home: &Path, id: &str, why: &str) {
        let before = ok(home, &["journal-open"]);
        for how in ["--made", "--not-made"] {
            let (rc, line) = by_hand(home, id, how).unwrap_err();
            assert_eq!(rc, 1, "{line}");
            assert!(line.contains(why) && !line.contains('\n'), "{line}");
        }
        assert_eq!(ok(home, &["journal-open"]), before);
    }

    fn said(home: &Path) -> String {
        let open = ok(home, &["journal-open"]);
        let word = open["actions"][0]["evidence"]["person"].as_str();
        word.unwrap_or_default().into()
    }

    #[test]
    fn a_person_settles_a_marked_row() {
        for (how, says) in [("--made", "as made."), ("--not-made", "as not made.")] {
            let home = home("hand-ok");
            lost(&home, 1000, true);
            let line = by_hand(&home, "1", how).unwrap();
            assert!(line.contains(says), "{line}");
            assert_eq!(said(&home), &how[2..]);
        }
    }

    /// Until a poll has closed the row, the last word stands; then none is
    /// taken, and the line says why.
    #[test]
    fn a_word_is_taken_back_until_a_poll_has_acted_on_it() {
        for (first, then, line) in [
            ("--made", "--not-made", "is changed from made to not made."),
            ("--not-made", "--made", "is changed from not made to made."),
        ] {
            let home = home("hand-back");
            lost(&home, 1000, true);
            by_hand(&home, "1", first).unwrap();
            let again = by_hand(&home, "1", first).unwrap();
            assert!(again.contains("already; nothing was changed"), "{again}");
            let changed = by_hand(&home, "1", then).unwrap();
            assert!(changed.contains(line), "{changed}");
            assert_eq!(said(&home), &then[2..]);
            // The program's own mark does not take the word off.
            ok(&home, &["journal-settle", "--action", "1", "--for-person"]);
            assert_eq!(said(&home), &then[2..]);
            let end = match then {
                "--made" => &["journal-settle", "--action", "1", "--result", "ok"][..],
                _ => &["journal-settle", "--action", "1", "--abandoned"],
            };
            ok(&home, end);
            refused(&home, "1", "a poll has acted already on your word");
        }
    }

    /// Typed in two terminals at once: both are taken, one after the other,
    /// and the row holds one of the two words whole.
    #[test]
    fn two_words_at_once_leave_the_last_one() {
        let home = home("hand-two");
        lost(&home, 1000, true);
        let at: &Path = &home;
        let lines = std::thread::scope(|s| {
            let all = ["--made", "--not-made", "--made", "--not-made"]
                .map(|how| s.spawn(move || by_hand(at, "1", how).unwrap()));
            all.map(|t| t.join().unwrap())
        });
        let firsts = lines
            .iter()
            .filter(|l| l.contains("is on record as") && !l.contains("already"));
        assert_eq!(firsts.count(), 1, "{lines:?}");
        assert!(["made", "not-made"].contains(&said(&home).as_str()));
    }

    /// Another command that does not end is waited for, and not for ever.
    #[test]
    fn a_command_that_does_not_end_is_not_waited_for_without_end() {
        let home = home("hand-turn");
        lost(&home, 1000, true);
        let lock = Home::new(&*home).state(State::ByHandLock);
        let _held = tehas_core::lock::try_lock(&lock).unwrap();
        let (rc, line) = by_hand(&home, "1", "--made").unwrap_err();
        assert_eq!(rc, 1);
        assert!(
            line.contains("another such command has run for 10 seconds"),
            "{line}"
        );
    }

    /// A row of 1.x keeps no write a poll could settle by, so it is closed
    /// at once.
    #[test]
    fn a_row_with_no_write_is_settled_at_once() {
        for how in ["--made", "--not-made"] {
            let home = home("hand-1x");
            intended(&home);
            ok_at(&home, 1000, &["journal-attempt", "--action", "1"]);
            let line = by_hand(&home, "1", how).unwrap();
            assert!(line.contains("closed now"), "{line}");
            assert_eq!(ok(&home, &["journal-open"])["actions"], json!([]));
            refused(&home, "1", "keeps no write, so it was closed at once");
        }
    }

    /// Nor does a poll settle a row that lacks its time: the answer does not
    /// promise that the word can be taken back.
    #[test]
    fn a_row_that_lacks_its_time_is_said_to_be_closed() {
        let home = home("hand-time");
        lost(&home, 1000, true);
        let db = Home::new(&*home).state_dir().join("tehas.db");
        let c = rusqlite::Connection::open(db).unwrap();
        c.execute("UPDATE actions SET attempted_at = NULL", [])
            .unwrap();
        let line = by_hand(&home, "1", "--made").unwrap();
        assert!(
            line.contains("closed now") && !line.contains("back"),
            "{line}"
        );
        assert_eq!(ok(&home, &["journal-open"])["actions"], json!([]));
    }

    #[test]
    fn a_wrong_number_is_refused() {
        let home = home("hand-number");
        lost(&home, 1000, true);
        refused(&home, "12", "is not on record");
    }

    fn intended(home: &Path) {
        ok_at(home, 1000, &["poll-begin"]);
        let words = ["--kind", "issue-close", "--issue", "7", "--args", "{}"];
        let mut rec = vec!["journal-record", "--poll", "1000", "--before", "1000"];
        rec.extend(words);
        ok_at(home, 1000, &rec);
    }

    #[test]
    fn a_write_that_was_never_sent_is_refused() {
        let home = home("hand-intended");
        intended(&home);
        refused(&home, "1", "was never sent");
    }

    #[test]
    fn a_row_of_a_running_cycle_is_refused() {
        let home = home("hand-cycle");
        lost(&home, 1000, true);
        let at = Home::new(&*home);
        std::fs::create_dir_all(at.cycles_dir()).unwrap();
        let held = tehas_core::lock::try_lock(&at.cycle_note(7, Note::Lock)).unwrap();
        refused(&home, "1", "the cycle of #7 is running");
        drop(held);
        by_hand(&home, "1", "--made").unwrap();
    }

    #[test]
    fn a_row_is_refused_while_a_poll_holds_its_lock() {
        let home = home("hand-poll");
        lost(&home, 1000, true);
        let lock = Home::new(&*home).state(State::DispatchLock);
        let held = tehas_core::lock::try_lock(&lock).unwrap();
        refused(&home, "1", "a poll is running");
        drop(held);
        by_hand(&home, "1", "--made").unwrap();
    }

    #[test]
    fn a_row_inside_its_settle_time_is_refused() {
        let home = home("hand-early");
        lost(&home, NOW - 100, true);
        refused(&home, "1", "may still land until 1970-01-02T");
    }

    /// A row made by a clock that was ahead is not refused until that time.
    #[test]
    fn a_marked_row_of_a_clock_that_was_ahead_is_settled() {
        let home = home("hand-ahead");
        lost(&home, NOW + 5000, true);
        by_hand(&home, "1", "--made").unwrap();
    }

    #[test]
    fn a_row_a_poll_can_still_settle_is_refused() {
        let home = home("hand-read");
        lost(&home, 1000, false);
        refused(&home, "1", "can still be settled by a poll");
    }

    #[test]
    fn the_switches_of_a_person_and_of_the_program_do_not_mix() {
        for more in [["--made", "--not-made"], ["--made", "--abandoned"]] {
            let mut args = vec!["journal-settle", "--action", "1"];
            args.extend(more);
            let args: Vec<String> = args.into_iter().map(String::from).collect();
            assert!(crate::verbs::parse(&args).unwrap().is_err(), "{more:?}");
        }
    }
}
