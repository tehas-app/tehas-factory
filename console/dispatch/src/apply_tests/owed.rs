//! A lost note over several polls: what is known of it, a person's word
//! among it, holds whatever ends a poll between two steps.

use super::*;
use tehas_core::owed::{Known, Owed, TRIED};
use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op, TicketsOp, World as Site};
use tehas_ports::{AccountKind, Mark, Standing, State};

fn people() -> Site {
    let site = Site::new()
        .with_account("alice", AccountKind::Person, Standing::None)
        .with_account("outsider", AccountKind::Bot, Standing::None)
        .ticket(7, |t| t.mark(Mark::State(State::NeedsPerson)));
    site.set_now(tehas_ports::At::new(tehas_core::time::now()));
    site
}

fn crowd(site: &Site, n: usize) {
    for i in 0..n {
        site.add_comment(7, "alice", &format!("chat {i}")).unwrap();
    }
}

fn copy(site: &Site) {
    site.add_comment(7, "outsider", "The cycle stopped.")
        .unwrap();
}

fn stopped() -> Write {
    Write::TicketNote {
        ticket: ticket_7(),
        body: Body::Text("The cycle stopped.".into()),
        markers: vec![],
    }
}

/// A row as `journal-open` answers it.
#[derive(Clone)]
struct Open {
    row: Value,
}

/// The open row 3 of `write` past its settle time, with what `person` said:
/// a word, true where it waits for one.
fn row(write: &Write, person: impl serde::Serialize) -> Open {
    let kept = tehas_core::journal::kept(write).unwrap();
    let at = tehas_core::time::now() - 70;
    let mut row = open_write!(3, "comment-post", kept);
    row["attempted_at"] = json!(at);
    row["evidence"] = json!({"ended": at, "person": person});
    Open { row }
}

/// One poll of its own memory over the open `rows`.
fn poll(t: &mut World, rows: &[Open]) -> Vec<String> {
    t.w.looked.clear();
    t.w.unclosed.clear();
    left_open(t, rows.iter().map(|r| r.row.clone()).collect());
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    t.w.owed_notes(&mut log);
    log
}

fn faulty_reads(t: &mut World, f: &impl tehas_ports::Site) {
    let writes = t.w.ports.take().unwrap().writes;
    t.w.ports = Some(Handles {
        writes,
        ..site_handles(f)
    });
}

fn heals(t: &World, name: &str) {
    fs::remove_file(t.dir.join(format!("fail-{name}"))).unwrap();
}

fn on_file(t: &World) -> Vec<Owed> {
    tehas_core::owed::read(std::path::Path::new(&t.w.home), 7).unwrap()
}

/// A word a person typed, in a poll that cannot go on with the note: the
/// polls after it do, each word its own way and once.
#[test]
fn a_persons_word_outlives_the_poll_that_closed_the_row() {
    for (said, sent) in [("made", 0), ("not-made", 1)] {
        for (crowded, fails) in [
            (false, "store"),
            (true, "store"),
            (false, "read"),
            (true, "read"),
        ] {
            let site = people();
            match crowded {
                true => crowd(&site, 101),
                false => copy(&site),
            }
            let mut t = world();
            let once = Faulty::new(FakeSite::new(&site))
                .on(Op::Tickets(TicketsOp::Several), Fault::Unreachable)
                .times(1);
            match fails {
                "read" => faulty_reads(&mut t, &once),
                _ => {
                    reads_from(&mut t, &site);
                    t.fail("store", "cycle-show|busy");
                }
            }
            let file = owe(&t, 70, 0, None);
            let log = poll(&mut t, &[row(&stopped(), said)]);
            assert_eq!(settled(&t).len(), 1, "{log:?}");
            assert_eq!((sent_notes(&t), file.exists()), (0, true), "{log:?}");
            if fails == "store" {
                heals(&t, "store");
            }
            let mut log = poll(&mut t, &[]);
            log.extend(poll(&mut t, &[]));
            assert_eq!((sent_notes(&t), file.exists()), (sent, false), "{log:?}");
            let line = log
                .iter()
                .any(|l| l.contains("a person said that it is there"));
            assert_eq!(line, said == "made", "{log:?}");
        }
    }
}

/// While the row is open the row decides: a poll that ended before it closed
/// the row leaves nothing that outlives another word.
#[test]
fn a_word_changed_before_its_row_closed_is_the_one_that_counts() {
    for (first, then, sent) in [("made", "not-made", 1), ("not-made", "made", 0)] {
        let site = people();
        copy(&site);
        let mut t = world();
        reads_from(&mut t, &site);
        let file = owe(&t, 70, 0, None);
        t.fail("store", "journal-settle|busy");
        let log = poll(&mut t, &[row(&stopped(), first)]);
        assert_eq!((sent_notes(&t), file.exists()), (0, true), "{log:?}");
        assert_eq!(on_file(&t)[0].known.as_ref().unwrap().made, first == "made");
        heals(&t, "store");
        let log = poll(&mut t, &[row(&stopped(), then)]);
        assert_eq!((sent_notes(&t), file.exists()), (sent, false), "{log:?}");
    }
}

/// Of two sends of one note, one there is enough: "not made" of the other
/// does not send a third.
#[test]
fn one_row_made_is_not_undone_by_another() {
    let site = people();
    copy(&site);
    let mut t = world();
    reads_from(&mut t, &site);
    owe(&t, 70, 0, None);
    let mut other = row(&stopped(), true);
    other.row["id"] = json!(4);
    poll(&mut t, &[row(&stopped(), "made"), other.clone()]);
    other.row["evidence"]["person"] = json!("not-made");
    let log = poll(&mut t, &[other]);
    assert_eq!((sent_notes(&t), on_file(&t).len()), (0, 0), "{log:?}");
}

/// The end cannot be kept: the row is not closed, and says so.
#[test]
fn a_row_stays_open_while_its_end_cannot_be_kept() {
    let site = people();
    copy(&site);
    let mut t = world();
    reads_from(&mut t, &site);
    let file = owe(&t, 70, 0, None);
    let new = file.with_extension("json.new");
    fs::create_dir(&new).unwrap();
    let log = poll(&mut t, &[row(&stopped(), "not-made")]);
    assert_eq!((settled(&t).len(), sent_notes(&t)), (0, 0), "{log:?}");
    assert!(
        log[0].contains("stays open, for its end could not be kept"),
        "{log:?}"
    );
    fs::remove_dir(&new).unwrap();
    poll(&mut t, &[row(&stopped(), "not-made")]);
    assert_eq!((sent_notes(&t), file.exists()), (1, false));
}

/// The send after `--not-made` is refused once: the word holds, and what was
/// known is off the file before the note goes again.
#[test]
fn a_refused_send_keeps_the_word() {
    let site = people();
    copy(&site);
    let mut t = world();
    reads_from(&mut t, &site);
    let file = owe(&t, 70, 0, None);
    t.fail("send", "The cycle stopped.|no");
    let log = poll(&mut t, &[row(&stopped(), "not-made")]);
    assert_eq!((sent_notes(&t), file.exists()), (1, true), "{log:?}");
    heals(&t, "send");
    t.fail("send", "The cycle stopped.|maybe");
    poll(&mut t, &[]);
    assert_eq!(sent_notes(&t), 2);
    assert_eq!(on_file(&t)[0].known, None, "the new send has its own end");
    heals(&t, "send");
    // Its row is closed by a read that found it made.
    crowd(&site, 101);
    let mut kept = on_file(&t);
    kept[0].known = Some(Known {
        row: 9,
        made: true,
        id: String::new(),
        person: false,
    });
    tehas_core::owed::keep(std::path::Path::new(&t.w.home), 7, &kept).unwrap();
    poll(&mut t, &[]);
    assert_eq!((sent_notes(&t), file.exists()), (2, false));
}

/// A dry poll names the issue of a write left open and of a note left owed, and
/// sends neither.
#[test]
fn a_dry_poll_says_what_is_left_open_and_owed_and_sends_nothing() {
    let site = people();
    let mut t = world();
    reads_from(&mut t, &site);
    let file = owe(&t, 70, 0, None);
    left_open(&t, json!([row(&stopped(), ()).row]));
    let settle = t.w.would_settle();
    assert_eq!(
        settle,
        ["would settle a write on #7 that an earlier poll left open: comment-post"]
    );
    let owed = t.w.would_send_owed();
    assert_eq!(
        owed,
        ["would send on #7 each note that its last cycle left owed, where it still counts (1)"]
    );
    assert_eq!((sent_notes(&t), file.exists()), (0, true));
    std::fs::write(&file, "{").unwrap();
    let broken = "would drop the notes that the last cycle of #7 left owed, for they do not read";
    assert_eq!(t.w.would_send_owed(), [broken]);
    assert!(file.exists());
}

/// The settle read the note as not made, and comments past what a read takes
/// land before the poll reads for the note, or after the site refused it.
#[test]
fn a_note_known_not_made_goes_again_on_a_crowded_issue() {
    let site = people();
    crowd(&site, 100);
    let mut t = world();
    let comments = Op::Blueprints(BlueprintsOp::Comments);
    let f = Faulty::new(FakeSite::new(&site)).when(comments, 2, |w| {
        w.add_comment(7, "alice", "one more").unwrap();
    });
    faulty_reads(&mut t, &f);
    let file = owe(&t, 70, 0, None);
    let log = poll(&mut t, &[row(&stopped(), ())]);
    assert_eq!((sent_notes(&t), file.exists()), (1, false), "{log:?}");

    let site = people();
    let mut t = world();
    reads_from(&mut t, &site);
    let file = owe(&t, 70, 0, None);
    t.fail("send", "The cycle stopped.|no");
    poll(&mut t, &[]);
    heals(&t, "send");
    crowd(&site, 101);
    let log = poll(&mut t, &[]);
    assert_eq!((sent_notes(&t), file.exists()), (2, false), "{log:?}");
}

/// No read can tell and no row is open: said each poll, and dropped after a
/// day by a poll that read whole. A read that failed neither starts the day
/// nor ends it.
#[test]
fn a_note_no_read_can_tell_of_is_said_and_dropped_after_a_day() {
    let comments = Op::Blueprints(BlueprintsOp::Comments);
    for down in [comments, Op::Tickets(TicketsOp::Several)] {
        let site = people();
        copy(&site);
        let mut t = world();
        let broken = Faulty::new(FakeSite::new(&site)).on(down, Fault::Unreachable);
        faulty_reads(&mut t, &broken);
        let file = owe(&t, 70, 0, None);
        let log = poll(&mut t, &[]);
        assert_eq!(log.len(), 1, "{log:?}");
        assert_eq!(on_file(&t)[0].tried_since, None);
        reads_from(&mut t, &site);
        for _ in 0..2 {
            let log = poll(&mut t, &[]);
            assert!(
                log[0].contains("cannot go on: a comment with the same text"),
                "{log:?}"
            );
        }
        let home = std::path::PathBuf::from(&t.w.home);
        let mut kept = on_file(&t);
        *kept[0].tried_since.as_mut().unwrap() -= TRIED;
        tehas_core::owed::keep(&home, 7, &kept).unwrap();
        faulty_reads(&mut t, &broken);
        poll(&mut t, &[]);
        assert!(file.exists());
        reads_from(&mut t, &site);
        let log = poll(&mut t, &[]);
        assert!(log[0].contains("is dropped after a day"), "{log:?}");
        assert_eq!((sent_notes(&t), file.exists()), (0, false));
    }
}

/// The day of a note the site refuses counts from the first refusal, and an
/// account that is signed out has no day.
#[test]
fn the_day_of_a_refused_note_counts_from_its_first_refusal() {
    let site = people();
    let mut t = world();
    reads_from(&mut t, &site);
    let file = owe(&t, 2 * TRIED, 0, None);
    t.fail("send", "The cycle stopped.|signed-out");
    poll(&mut t, &[]);
    assert_eq!(on_file(&t)[0].tried_since, None);
    heals(&t, "send");
    t.fail("send", "The cycle stopped.|no");
    let log = poll(&mut t, &[]);
    assert!(file.exists(), "{log:?}");
    let mut kept = on_file(&t);
    *kept[0].tried_since.as_mut().unwrap() -= TRIED;
    tehas_core::owed::keep(std::path::Path::new(&t.w.home), 7, &kept).unwrap();
    let log = poll(&mut t, &[]);
    assert!(log[0].contains("is dropped after a day"), "{log:?}");
    assert!(!file.exists());
}

/// The site shows no such issue: said, and dropped after a day.
#[test]
fn a_note_of_an_issue_that_is_gone_is_dropped_after_a_day() {
    let mut t = world();
    reads_from(&mut t, &Site::new());
    let file = owe(&t, 70, 0, None);
    let log = poll(&mut t, &[]);
    assert!(
        log[0].contains("the site shows no issue of that number"),
        "{log:?}"
    );
    let mut kept = on_file(&t);
    *kept[0].tried_since.as_mut().unwrap() -= TRIED;
    tehas_core::owed::keep(std::path::Path::new(&t.w.home), 7, &kept).unwrap();
    poll(&mut t, &[]);
    assert!(!file.exists());
}

/// A park's question that goes on by a person's word, or is given up, leaves
/// no running mark, on a crowded issue too. The note goes when both marks
/// went.
#[test]
fn a_question_that_is_dropped_leaves_a_park_a_person_can_start_again() {
    for given_up in [false, true] {
        let site = people().ticket(7, |t| t.mark(running()));
        crowd(&site, 101);
        let mut t = world();
        reads_from(&mut t, &site);
        let file = owe(&t, 70, 0, Some("retry,leave"));
        let rows = match given_up {
            false => vec![row(&stopped(), "made")],
            true => {
                let mut kept = on_file(&t);
                kept[0].tried_since = Some(tehas_core::time::now() - TRIED);
                tehas_core::owed::keep(std::path::Path::new(&t.w.home), 7, &kept).unwrap();
                vec![]
            }
        };
        t.fail("send", "Unmark|no");
        poll(&mut t, &rows);
        assert!(file.exists());
        heals(&t, "send");
        let log = poll(&mut t, &[]);
        assert!(!file.exists(), "{log:?}");
        let off = t.writes().iter().filter(|c| c.contains("Unmark")).count();
        assert_eq!((off, sent_notes(&t)), (2, 0), "{log:?}");
        let last = log.last().unwrap();
        assert!(!last.contains("park was asked"), "{log:?}");
        assert!(
            last.ends_with(&format!("{} starts the issue again", crate::decide::READY)),
            "{log:?}"
        );
        let why = match given_up {
            false => "a person said",
            true => "as far as the factory knows, no question was asked",
        };
        assert!(last.contains(why), "{log:?}");
    }
}

/// The poll's own question of a park, lost: it is kept with its text, so a
/// person's word on it holds as on a cycle's note.
#[test]
fn the_polls_own_question_keeps_what_a_person_said() {
    use tehas_core::question::{q_render, Kind};
    let body = q_render(
        Kind::Park,
        7,
        1,
        &json!({"text": "It stopped.", "retry": true, "comments": false}),
        "",
    );
    let ask = json!([{"park_ask": 7, "first": "park #7", "body": body,
        "offers": "retry,leave", "since": tehas_core::time::now() - 100}]);
    for (said, asked) in [("made", 1), ("not-made", 2)] {
        let site = people().ticket(7, |t| t.mark(running()));
        let mut t = world();
        reads_from(&mut t, &site);
        fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
        t.fail("send", "It stopped.|maybe");
        t.apply(ask.clone());
        let kept = on_file(&t);
        assert_eq!(kept[0].offers.as_deref(), Some("retry,leave"));
        heals(&t, "send");
        crowd(&site, 101);
        // The issue cannot be read in the poll that closes the row.
        t.fail("store", "cycle-show|busy");
        poll(&mut t, &[row(&kept[0].note, said)]);
        heals(&t, "store");
        let log = poll(&mut t, &[]);
        let sends = t
            .writes()
            .iter()
            .filter(|c| c.contains("It stopped."))
            .count();
        assert_eq!((sends, on_file(&t).len()), (asked, 0), "{said}: {log:?}");
        let record = t
            .calls()
            .iter()
            .any(|c| c.starts_with("store question-asked"));
        assert_eq!(record, said == "not-made");
    }
}

/// A lost comment on a pull request has its row under the pull request, and
/// that row holds it.
#[test]
fn a_change_comment_waits_for_its_own_row() {
    let site = people().change(9, "work", |c| c.title("work"));
    let mut t = world();
    reads_from(&mut t, &site);
    owe(&t, 70, 0, None);
    let mut kept = on_file(&t);
    kept[0].note = Write::CommentChange {
        no: tehas_ports::ChangeNo::new(9).unwrap(),
        body: Body::Text("The cycle stopped.".into()),
        markers: vec![],
    };
    let home = std::path::PathBuf::from(&t.w.home);
    tehas_core::owed::keep(&home, 7, &kept).unwrap();
    let now = tehas_core::time::now();
    let mut open = row(&kept[0].note, ());
    open.row["issue"] = json!(9);
    open.row["attempted_at"] = json!(now);
    open.row["evidence"] = json!({ "ended": now });
    let log = poll(&mut t, &[open.clone()]);
    assert_eq!(sent_notes(&t), 0, "{log:?}");
    let note = kept[0].note.clone();
    assert!(matches!(
        t.w.send(7, &note),
        tehas_core::journal::Wrote::Unknown(_, None)
    ));
    open.row["evidence"] = json!({"ended": now - 70, "person": "not-made"});
    poll(&mut t, &[open]);
    assert_eq!((sent_notes(&t), on_file(&t).len()), (1, 0));
}

/// The site answered the question sent again, and the store did not take the
/// settle of its row: the id is the answer's.
#[test]
fn a_question_sent_again_is_on_record_though_its_settle_was_busy() {
    let site = people();
    let mut t = world();
    reads_from(&mut t, &site);
    let file = owe(&t, 70, 0, Some("retry,leave"));
    t.fail("store", "journal-settle|busy");
    let log = poll(&mut t, &[]);
    assert_eq!((sent_notes(&t), file.exists()), (1, false), "{log:?}");
    let calls = t.calls();
    let asked = calls.iter().find(|c| c.starts_with("store question-asked"));
    assert!(asked.expect("on record").contains("4001"), "{calls:?}");
}

/// A cycle that started and ended while the poll read: its note stays, and
/// the older one is not sent.
#[test]
fn a_newer_cycles_note_is_not_replaced() {
    let site = people();
    let mut t = world();
    let home = std::path::PathBuf::from(&t.w.home);
    let new = Owed {
        attempt: 1,
        started: None,
        note: Write::TicketNote {
            ticket: ticket_7(),
            body: Body::Text("The second cycle stopped.".into()),
            markers: vec![],
        },
        since: tehas_core::time::now(),
        ended: tehas_core::time::now(),
        offers: None,
        known: None,
        tried_since: None,
    };
    let (at, kept) = (home.clone(), new.clone());
    let f = Faulty::new(FakeSite::new(&site)).when(Op::Tickets(TicketsOp::Several), 1, move |_| {
        tehas_core::owed::keep(&at, 7, std::slice::from_ref(&kept)).unwrap();
    });
    faulty_reads(&mut t, &f);
    owe(&t, 70, 0, None);
    let log = poll(&mut t, &[]);
    assert_eq!((sent_notes(&t), on_file(&t)), (0, vec![new]), "{log:?}");
    assert!(log[0].contains("were replaced"), "{log:?}");
}

/// The poll's line asks whose comment it is, crowded or not, and the
/// commands can be typed in a home whose path has a space.
#[test]
fn the_line_of_a_lost_comment_asks_whose_it_is() {
    let site = people();
    site.add_comment(7, "alice", "The cycle stopped.").unwrap();
    crowd(&site, 101);
    let mut t = world();
    reads_from(&mut t, &site);
    t.w.home = t.w.home.join("a home");
    let (log, _) = one_settle(&mut t, &stopped(), ended(70));
    assert!(
        log[0].contains("It is there, written by the factory's own account: `TEHAS_HOME='/"),
        "{log:?}"
    );
    assert!(
        log[0].contains("/a home/libexec/store' journal-settle --action 3 --made`"),
        "{log:?}"
    );
}

/// `--not-made`, then `bad_polls` polls in which each of `fails` stands in the
/// way of the send: the word is on file after them, and the note goes once
/// when all is well again.
fn word_holds_over(fails: &[(&str, &str)], bad_polls: usize, offers: Option<&str>) {
    let site = people();
    crowd(&site, 101);
    let mut t = world();
    reads_from(&mut t, &site);
    let file = owe(&t, 70, 0, offers);
    for (name, what) in fails {
        t.fail(name, what);
    }
    let mut log = poll(&mut t, &[row(&stopped(), "not-made")]);
    for _ in 1..bad_polls {
        log.extend(poll(&mut t, &[]));
    }
    let tried = sent_notes(&t);
    for (name, _) in fails {
        heals(&t, name);
    }
    let known = on_file(&t)[0].known.clone();
    // A minute and more goes by.
    let mut kept = on_file(&t);
    kept[0].ended = tehas_core::time::now() - 70;
    tehas_core::owed::keep(std::path::Path::new(&t.w.home), 7, &kept).unwrap();
    for _ in 0..3 {
        log.extend(poll(&mut t, &[]));
    }
    assert_eq!(
        (known.is_some(), sent_notes(&t) - tried, file.exists()),
        (true, 1, false),
        "known on file, sent when all is well again, file: {log:#?}"
    );
}

#[test]
fn a_word_holds_over_a_store_that_takes_no_row() {
    word_holds_over(&[("store", "journal-record|busy")], 1, None);
}

#[test]
fn a_word_holds_over_two_refusals() {
    word_holds_over(&[("send", "The cycle stopped.|no")], 2, None);
}

#[test]
fn a_word_holds_over_two_polls_signed_out() {
    word_holds_over(&[("send", "The cycle stopped.|signed-out")], 2, None);
}

#[test]
fn a_word_holds_over_one_refusal() {
    word_holds_over(&[("send", "The cycle stopped.|no")], 1, None);
}

#[test]
fn a_word_on_a_question_holds_over_a_store_that_takes_no_row() {
    word_holds_over(&[("store", "journal-record|busy")], 1, Some("retry,leave"));
}

/// An older cycle's row of the same text, said made, and a newer cycle's note.
#[test]
fn an_older_rows_made_does_not_swallow_a_newer_note() {
    let site = people();
    let mut t = world();
    reads_from(&mut t, &site);
    let file = owe(&t, 70, 0, None);
    let mut old = row(&stopped(), "made");
    let at = tehas_core::time::now() - 5000;
    old.row["attempted_at"] = json!(at);
    old.row["evidence"]["ended"] = json!(at);
    let mut log = poll(&mut t, &[old]);
    log.extend(poll(&mut t, &[]));
    assert_eq!((sent_notes(&t), file.exists()), (1, false), "{log:#?}");
}

/// The cycle on record of issue 7, attempt 0, started at `started`.
fn cycle_since(t: &World, started: i64) {
    let cycle = json!({"attempt": 0, "started_at": started});
    let shown = json!({"api": 1, "verb": "cycle-show", "ok": true, "cycle": cycle});
    fs::write(t.dir.join("cycle"), shown.to_string()).unwrap();
}

/// The one note owed on issue 7, with the start of its cycle.
fn started(t: &World, started: Option<i64>) {
    let mut notes = on_file(t);
    notes[0].started = started;
    tehas_core::owed::keep(std::path::Path::new(&t.w.home), 7, &notes).unwrap();
}

/// The numbers of an issue's cycles come again after an older store is put
/// back: the note of the cycle that had the number before is dropped, and its
/// question is not put on record, or an old reply to it could start a cycle.
#[test]
fn a_note_of_another_cycle_of_its_number_is_dropped() {
    let now = tehas_core::time::now();
    for own in [Some(now - 9000), None] {
        for offers in [None, Some("retry,leave")] {
            for there in [false, true] {
                let site = people();
                let mut t = world();
                let ago = 3 * 86_400;
                if there {
                    site.set_now(tehas_ports::At::new(now - ago));
                    site.add_comment(7, tehas_ports::fake::FACTORY, "The cycle stopped.")
                        .unwrap();
                }
                reads_from(&mut t, &site);
                let file = owe(&t, ago, 0, offers);
                started(&t, own);
                cycle_since(&t, now - 600);
                let log = poll(&mut t, &[]);
                let what = format!("{own:?} {offers:?} {there} {log:?}");
                assert_eq!((sent_notes(&t), file.exists()), (0, false), "{what}");
                assert!(log[0].contains("a newer cycle has started"), "{what}");
                let calls = t.calls();
                assert!(
                    !calls.iter().any(|c| c.contains("question-asked")),
                    "{what}"
                );
            }
        }
    }
}

/// A clock put back while the cycle ran gives its note a time before its
/// start, by any length: the note names its cycle, so it is not lost. One of
/// 2.3.0 names none: up to a day before the start it may be that cycle's own,
/// so it is kept.
#[test]
fn a_clock_put_back_loses_no_note() {
    let now = tehas_core::time::now();
    for (own, start) in [
        (Some(now + 9 * 86_400), now + 9 * 86_400),
        (Some(now - 75), now - 75),
        (None, now - 75),
        (None, now + 3600),
        (None, now - 75 + 86_400),
    ] {
        let site = people();
        let mut t = world();
        reads_from(&mut t, &site);
        let file = owe(&t, 70, 0, None);
        started(&t, own);
        cycle_since(&t, start);
        let log = poll(&mut t, &[]);
        let what = format!("{own:?} {start} {log:?}");
        assert_eq!((sent_notes(&t), file.exists()), (1, false), "{what}");
    }
}
