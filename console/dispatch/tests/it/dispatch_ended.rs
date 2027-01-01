//! A cycle whose end is on record and whose issue was never told, as when the
//! adapter host was down as it ended: the issue still carries the running
//! mark. The poll tells it the end from the store's record, and asks the
//! question of its park.

use crate::common;

use common::*;
use serde_json::json;
use tehas_core::home::State as HomeState;
use tehas_ports::fake::{Fault, Faulty, Op, TicketsOp, World as Site};
use tehas_ports::{At, Happened, Mark, State};

const RUNNING: Mark = Mark::State(State::Running);
const ATTENTION: Mark = Mark::State(State::NeedsPerson);
const QUESTION: Mark = Mark::State(State::Question);

/// What the poll says where it knows no end.
const UNKNOWN: &str = "or never started";

/// #8 open and marked as running since `ago` seconds.
fn site(ago: i64) -> Site {
    let since = At::new(tehas_core::time::now() - ago);
    default_world().ticket(8, |t| {
        t.title("Eight").text(common::WORDS).mark(RUNNING).event(
            Happened::Marked(RUNNING),
            Some("tehas-bot"),
            Some(since),
        )
    })
}

/// `site`, with #8's history of marks past what a read holds whole: a mark
/// put on and taken off more often than the board reads (#5657).
fn past_the_read(ago: i64) -> Site {
    let since = At::new(tehas_core::time::now() - ago);
    let past = 2 * (tehas_ports::ALL_MAX.get() + 1);
    let early = At::new(since.secs() - 100_000);
    default_world().ticket(8, |t| {
        t.title("Eight")
            .text(common::WORDS)
            .mark(RUNNING)
            .events(past, early)
            .event(Happened::Marked(RUNNING), Some("tehas-bot"), Some(since))
    })
}

/// #8's cycle on record as ended, parked on its cap with no question.
fn parked_end(w: &World) {
    w.t_ended(
        8,
        "alice",
        "approved",
        &[
            "--step",
            "develop",
            "--rc",
            "30",
            "--cap",
            "verify-failed:develop",
            "--parked",
        ],
    );
    w.t_park(8, "verify-failed:develop", "-", &["--step", "develop"]);
}

#[test]
fn a_parked_end_the_issue_was_not_told_is_told_with_its_question() {
    let w = World::new("ended-parked");
    parked_end(&w);
    let s = w.serve(site(600));
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(s.marks_of(8), [ATTENTION, QUESTION], "{}", r.out);
    let notes = s.notes_on(8);
    assert_eq!(notes.len(), 1, "{notes:?}");
    has(
        &notes[0],
        "Tehas cycle ended: status `failed`, last step `develop`, exit 30, cap `verify-failed:develop`.",
    );
    has(&notes[0], tehas_core::question::ASK_PARK);
    lacks(&notes[0], UNKNOWN);
    // The question is the one on record: an answer to it counts.
    let id = w.park_q(8);
    assert_ne!(id, "none");
    let q = w.row(&["question-known", "8", "--id", &id]);
    assert_eq!(json!([q["known"], q["answered"]]), json!([true, false]));
    // Told once: the next poll has nothing to add.
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(s.notes_on(8).len(), 1, "{}", r.out);
    assert_eq!(w.park_q(8), id);
}

/// An issue whose history of marks is past what the read holds is read
/// from its labels: its cycle that ended without a word is parked and the
/// issue handed to a person, as any other's. When the running mark went on
/// is in the history it cannot read, so the end on record is not told as
/// this mark's own: the note says what it says of an end it does not know.
#[test]
fn a_parked_end_of_an_issue_past_the_history_read_is_handed_to_a_person() {
    let w = World::new("ended-long");
    parked_end(&w);
    let s = w.serve(past_the_read(600));
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "the board could not read #8 whole");
    has(&r.out, "park #8: it is marked");
    lacks(&r.out, "skip #8");
    // Its marks as the site's list gives them: a read with its history would
    // be cut as the poll's is.
    let by = tehas_ports::Actor::Ours(tehas_ports::Scope::Full);
    let site = tehas_ports::fake::FakeSite::new(&s.world);
    let mut t = tehas_ports::Site::tickets(&site, &by, tehas_ports::Caller::new("law")).unwrap();
    let marks = t.several(&[s.world.key(8)]).pop().unwrap().1.unwrap().marks;
    assert_eq!(marks, [ATTENTION], "{}", r.out);
    let notes = s.notes_on(8);
    assert_eq!(notes.len(), 1, "{notes:?}");
    has(&notes[0], UNKNOWN);
}

#[test]
fn a_question_the_site_did_not_take_is_asked_by_the_next_poll() {
    let w = World::new("ended-again");
    parked_end(&w);
    let refused = Fault::Refused(tehas_ports::Refusal::Invalid);
    let note = Op::Tickets(TicketsOp::Note);
    let s = w.serve_with(site(600), |f: Faulty<_>| f.on(note, refused).times(1));
    let r = w.poll();
    has(&r.out, "the next poll tries again");
    // A person sees the park, and the running mark keeps the question owed.
    assert_eq!(s.marks_of(8), [RUNNING, ATTENTION], "{}", r.out);
    assert_eq!(w.park_q(8), "none");
    let r = w.poll();
    assert_eq!(s.marks_of(8), [ATTENTION, QUESTION], "{}", r.out);
    assert_eq!(s.notes_on(8).len(), 1, "{}", r.out);
    assert_ne!(w.park_q(8), "none");
}

#[test]
fn an_end_whose_question_stands_gets_its_marks_and_no_second_comment() {
    let w = World::new("ended-asked");
    parked_end(&w);
    w.store_ok(&["question-asked", "8", "--id", "4001", "--kind", "park"]);
    let s = w.serve(site(600));
    let r = w.poll();
    assert_eq!(s.marks_of(8), [ATTENTION, QUESTION], "{}", r.out);
    assert_eq!(s.notes_on(8), Vec::<String>::new());
    assert_eq!(w.park_q(8), "4001");
}

#[test]
fn a_merged_end_with_no_park_is_told_as_merged() {
    let w = World::new("ended-merged");
    w.t_ended(8, "alice", "approved", &["--status", "merged", "--rc", "0"]);
    let s = w.serve(site(600));
    let r = w.poll();
    assert_eq!(s.marks_of(8), [ATTENTION], "{}", r.out);
    let notes = s.notes_on(8);
    assert_eq!(notes.len(), 1, "{notes:?}");
    has(&notes[0], "Tehas cycle ended: status `merged`");
    lacks(&notes[0], UNKNOWN);
}

/// The end of an earlier cycle says nothing of a start that came after it.
#[test]
fn an_end_from_before_the_running_mark_is_not_told_as_its_own() {
    let w = World::new("ended-earlier");
    parked_end(&w);
    let s = w.serve(site(-3600));
    let r = w.poll();
    assert_eq!(s.marks_of(8), [ATTENTION], "{}", r.out);
    let notes = s.notes_on(8);
    assert_eq!(notes.len(), 1, "{notes:?}");
    has(&notes[0], UNKNOWN);
    assert_eq!(w.park_q(8), "none");
}

#[test]
fn an_end_the_store_cannot_say_waits_for_the_next_poll() {
    let w = World::new("ended-unread");
    parked_end(&w);
    let s = w.serve(site(600));
    w.store_answers(
        "history-show 8",
        1,
        "busy history-show: database is locked",
        0,
    );
    let r = w.poll();
    has(&r.out, "skip #8: how its cycle ended could not be read");
    assert_eq!(s.writes_on(8), [], "{}", r.out);
}

/// Open records that could not be read may hide the end: the issue waits,
/// and the next poll asks the question on record.
#[test]
fn an_end_behind_records_that_could_not_be_read_is_told_by_the_next_poll() {
    let w = World::new("ended-records");
    parked_end(&w);
    let s = w.serve(site(600));
    w.store_answers(
        "cycle-show --running",
        1,
        "busy cycle-show: database is locked",
        1,
    );
    let r = w.poll();
    has(&r.out, "skip #8: how its cycle ended could not be read");
    assert_eq!(s.writes_on(8), [], "{}", r.out);
    let r = w.poll();
    assert_eq!(s.marks_of(8), [ATTENTION, QUESTION], "{}", r.out);
    let notes = s.notes_on(8);
    assert_eq!(notes.len(), 1, "{notes:?}");
    lacks(&notes[0], UNKNOWN);
    assert_ne!(w.park_q(8), "none");
}

/// #8 whose first post of the question GitHub took without an answer.
fn site_that_took_it_unanswered(w: &World) -> Stand {
    let note = Op::Tickets(TicketsOp::Note);
    w.serve_with(site(600), |f: Faulty<_>| {
        f.on(note, Fault::TimeoutMaybe { applied: true }).times(1)
    })
}

#[test]
fn a_question_the_site_took_without_an_answer_is_found_not_asked_again() {
    let w = World::new("ended-maybe");
    parked_end(&w);
    let s = site_that_took_it_unanswered(&w);
    let r = w.poll();
    has(&r.out, "may have been made");
    assert_eq!(s.marks_of(8), [RUNNING, ATTENTION], "{}", r.out);
    for _ in 0..2 {
        let r = w.poll();
        assert_eq!(s.marks_of(8), [ATTENTION, QUESTION], "{}", r.out);
        assert_eq!(s.notes_on(8).len(), 1, "{}", r.out);
    }
    assert_ne!(w.park_q(8), "none");
}

#[test]
fn a_question_the_site_took_is_not_asked_again_after_a_poll_that_could_not_read_the_end() {
    let w = World::new("ended-maybe-unread");
    parked_end(&w);
    let s = site_that_took_it_unanswered(&w);
    w.poll();
    w.store_answers(
        "history-show 8",
        1,
        "busy history-show: database is locked",
        1,
    );
    let r = w.poll();
    has(&r.out, "skip #8: how its cycle ended could not be read");
    let r = w.poll();
    assert_eq!(s.notes_on(8).len(), 1, "{}", r.out);
    assert_eq!(s.marks_of(8), [ATTENTION, QUESTION], "{}", r.out);
    assert_ne!(w.park_q(8), "none");
}

/// #8's cycle on record as ended with its pull request waiting for a merge.
fn waiting_end(w: &World) {
    let how = ["--status", "handoff", "--step", "review", "--rc", "10"];
    let cap = ["--cap", "awaiting-human-merge"];
    w.t_ended(8, "alice", "approved", &[&how[..], &cap].concat());
}

const AWAITING: Mark = Mark::State(State::AwaitingMerge);

/// A finished cycle whose take-off of the running mark waited for a lost
/// claim, or whose new mark did not go on, or whose lost claim landed after
/// its end: the poll puts the marks right and parks nothing.
#[test]
fn a_pull_request_that_waits_for_its_merge_is_never_parked_for_its_marks() {
    let now = tehas_core::time::now();
    for (name, there, since) in [
        ("both", true, now - 600),
        ("only-running", false, now - 600),
        ("landed-late", true, now + 5),
    ] {
        let w = World::new(&format!("ended-merge-{name}"));
        waiting_end(&w);
        let s = w.serve(default_world().ticket(8, |t| {
            let t = t.title("Eight").text("Words.").mark(RUNNING);
            let t = if there { t.mark(AWAITING) } else { t };
            let at = Some(At::new(since));
            t.event(Happened::Marked(RUNNING), Some("tehas-bot"), at)
        }));
        let r = w.poll();
        assert_eq!(r.rc, 0, "{name}: {}", r.out);
        assert_eq!(s.marks_of(8), [AWAITING], "{name}: {}", r.out);
        assert_eq!(s.notes_on(8), Vec::<String>::new(), "{name}");
        lacks(&r.out, "park #8");
    }
}

/// The two ends of the lean driver that wait for a merge and have no cap: a
/// refresh that merged the branch in, and a pull request that a protected
/// branch holds. The same ends as a park, or of a start that is no refresh,
/// are a person's.
#[test]
fn a_lean_end_with_no_cap_that_waits_for_its_merge_is_never_parked_for_its_marks() {
    let refresh: &[&str] = &["--rc", "0"];
    let held: &[&str] = &["--rc", "10", "--failure-kind", "verify"];
    let cases: [(&str, &str, &[&str], bool, Mark); 6] = [
        ("refreshed", "refresh", refresh, false, AWAITING),
        ("protected", "approved", held, false, AWAITING),
        ("refreshed-parked", "refresh", refresh, true, ATTENTION),
        ("protected-parked", "approved", held, true, ATTENTION),
        ("no-refresh", "approved", refresh, false, ATTENTION),
        ("other-kind", "approved", &["--rc", "10"], false, ATTENTION),
    ];
    for (name, how, end, parked, mark) in cases {
        let w = World::new(&format!("ended-lean-{name}"));
        let mut args = vec!["--status", "handoff", "--step", "land"];
        args.extend(end);
        args.extend(parked.then_some("--parked"));
        if how == "refresh" {
            let head = "a".repeat(40);
            let of = ["--refresh-pr", "80", "--refresh-head", &head];
            w.t_approve(8, "alice", how, 1_700_000_000, &of);
            w.t_started(8, None, &[]);
            let end = [&["cycle-end", "8", "--attempt", "1"], &args[..]].concat();
            w.store_must(&end, None, Some("8"));
        } else {
            w.t_ended(8, "alice", how, &args);
        }
        let s = w.serve(site(600));
        let r = w.poll();
        assert_eq!(r.rc, 0, "{name}: {}", r.out);
        assert_eq!(
            s.marks_of(8),
            std::slice::from_ref(&mark),
            "{name}: {}",
            r.out
        );
        assert_eq!(r.out.contains("park #8"), mark == ATTENTION, "{name}");
    }
}

/// From the lost claim to the poll after the settle time: the open rows hold
/// the take-off, which is said and parks nothing, and the poll that settles
/// them takes the mark off.
#[test]
fn a_lost_claim_ends_as_a_pull_request_that_waits_for_its_merge() {
    // The claim was sent twice, so that it is there settles neither row
    // before the settle time.
    for (name, ago, marks) in [
        ("early", 30, vec![RUNNING, AWAITING]),
        ("late", 1400, vec![AWAITING]),
    ] {
        let w = World::new(&format!("ended-claim-{name}"));
        waiting_end(&w);
        let since = At::new(tehas_core::time::now() - 600);
        let s = w.serve(default_world().ticket(8, |t| {
            let t = t.title("Eight").text("Words.").mark(RUNNING).mark(AWAITING);
            t.event(Happened::Marked(RUNNING), Some("tehas-bot"), Some(since))
        }));
        let on = tehas_ports::Write::Mark {
            ticket: s.world.key(8),
            mark: RUNNING,
        };
        let write = serde_json::to_string(&on).unwrap();
        let args = json!({ "repo": s.world.project().as_str() }).to_string();
        for at in [ago, ago - 10].map(|ago| tehas_core::time::now() - ago) {
            let must = |args: &[&str]| {
                let r = w.store_at(at, args);
                assert_eq!(r.rc, 0, "{args:?}: {}", r.out);
                r.out
            };
            must(&["poll-begin"]);
            let poll = at.to_string();
            let made = must(&[
                "journal-record",
                "--poll",
                &poll,
                "--write",
                &write,
                "--args",
                &args,
                "--before",
                &poll,
            ]);
            let made: serde_json::Value = serde_json::from_str(&made).unwrap();
            let id = made["action"].to_string();
            must(&["journal-attempt", "--action", &id]);
            must(&["journal-settle", "--action", &id, "--result", "unknown"]);
        }
        let r = w.poll();
        assert_eq!(r.rc, 0, "{name}: {}", r.out);
        lacks(&r.out, "park #8");
        assert_eq!(s.marks_of(8), marks, "{name}: {}", r.out);
        assert_eq!(s.notes_on(8), Vec::<String>::new(), "{name}");
        if name == "early" {
            has(&r.out, "may still land until");
            let r = w.poll();
            lacks(&r.out, "may still land until");
            lacks(&r.out, "park #8");
        }
    }
}

/// A pull request closed unmerged, or a park the store did not take, ends with
/// the words of one that waits for its merge, and parked: a person's turn.
#[test]
fn a_parked_end_with_no_park_on_record_does_not_wait_for_a_merge() {
    let w = World::new("ended-parked-unrecorded");
    let end = ["--status", "handoff", "--step", "review", "--rc", "10"];
    let cap = ["--cap", "awaiting-human-merge", "--parked"];
    w.t_ended(8, "alice", "approved", &[&end[..], &cap].concat());
    let s = w.serve(site(600));
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(s.marks_of(8), [ATTENTION], "{}", r.out);
}

/// Three polls after a cycle's comment whose record got no answer: its row is
/// intended, the comment went with none, and a note of the same text is owed.
/// The row is closed, and the comment is not sent again, `there` or not yet to
/// be seen. The log does not say that it was not made.
#[test]
fn a_comment_that_went_with_no_row_is_not_sent_again_as_its_row_is_closed() {
    use tehas_ports::{Body, TicketKey, Write};
    let text = "Tehas cycle stopped, said once.";
    for there in [true, false] {
        let w = World::new(&format!("ended-no-row-{there}"));
        let now = tehas_core::time::now();
        w.t_ended(8, "alice", "approved", &["--step", "develop", "--rc", "30"]);
        let note = Write::TicketNote {
            ticket: TicketKey::Number(std::num::NonZeroU64::new(8).unwrap()),
            body: Body::Text(text.into()),
            markers: vec![],
        };
        let (since, at) = (now - 300, (now - 300).to_string());
        w.store_at(since, &["poll-begin"]);
        let kept = serde_json::to_string(&tehas_core::journal::kept(&note).unwrap()).unwrap();
        let args = r#"{"repo":"acme/widget","cycle":{"issue":8,"attempt":1}}"#;
        let mut record = vec!["journal-record", "--poll", &at, "--before", &at];
        record.extend(["--write", &kept, "--args", args]);
        let r = w.store_at(since, &record);
        assert_eq!(r.rc, 0, "{}", r.out);
        let owed = tehas_core::owed::Owed {
            attempt: 1,
            started: None,
            note,
            since,
            ended: now - 1,
            offers: None,
            known: None,
            tried_since: None,
        };
        tehas_core::owed::keep(&w.home, 8, &[owed]).unwrap();
        let s = w.serve(default_world().ticket(8, |t| {
            let t = t.title("Eight").text("Words.").mark(ATTENTION);
            match there {
                true => t.note(77, tehas_ports::fake::FACTORY, At::new(since + 1), text),
                false => t,
            }
        }));
        let mut out = String::new();
        for _ in 0..3 {
            let r = w.poll();
            assert_eq!(r.rc, 0, "{}", r.out);
            out += &r.out;
        }
        assert_eq!(s.notes_on(8), Vec::<String>::new(), "{there}: {out}");
        assert_eq!(w.store_ok(&["journal-open"])["actions"], json!([]), "{out}");
        has(&out, "is closed, for nothing records an attempt: look at ");
        lacks(&out, "did not happen");
        lacks(&out, "decides it again");
    }
}

/// A report that died after any number of the writes of a park, its end not on
/// record and its lock free: the polls leave the issue to a person, with one
/// comment at most, and start nothing.
#[test]
fn a_park_cut_off_at_any_step_is_a_persons_and_starts_nothing() {
    for step in 0..=5 {
        let w = World::new(&format!("ended-cut-{step}"));
        let now = tehas_core::time::now();
        w.t_approve(8, "alice", "approved", 1_700_000_000, &[]);
        w.t_started(8, Some(now - 7200), &[]);
        if step >= 2 {
            let question = if step >= 4 { "77" } else { "-" };
            w.t_park(8, "verify-failed:develop", question, &["--step", "develop"]);
        }
        let s = w.serve(default_world().ticket(8, |t| {
            let on = Happened::Marked(RUNNING);
            let since = Some(At::new(now - 7260));
            let mut t = t.title("Eight").text("Words.").mark(RUNNING);
            t = t.event(on, Some("tehas-bot"), since);
            if step >= 1 {
                t = t.mark(ATTENTION);
            }
            if step >= 3 {
                let at = At::new(now - 100);
                t = t.note(77, tehas_ports::fake::FACTORY, at, "The question.");
            }
            if step >= 5 {
                t = t.mark(QUESTION);
            }
            t
        }));
        let out: String = (0..3).map(|_| w.poll().out).collect();
        let marks = s.marks_of(8);
        assert!(!marks.contains(&RUNNING), "{step}: {marks:?} {out}");
        assert!(marks.contains(&ATTENTION), "{step}: {marks:?} {out}");
        assert!(s.notes_on(8).len() <= 1, "{step}: {out}");
        assert_eq!(w.calls("fake-start"), "", "{step}: {out}");
    }
}

/// #8's cycle parks and its question gets no answer, so the poll keeps it.
/// Then an older copy of the store is put back and #8 runs again: its new
/// cycle has the old one's number and a question of its own. The old question
/// is not asked again, nor put on record in the new one's place, where an old
/// reply to it could start a cycle.
#[test]
fn a_question_kept_before_an_older_store_was_put_back_is_not_the_newer_cycles() {
    let w = World::new("ended-older-store");
    let home = tehas_core::home::Home::new(&w.home);
    let (state, copies) = (home.state_dir(), home.state(HomeState::Backups));
    w.store_ok(&["backup"]);
    let is_copy = |f: &String| f.starts_with("tehas-") && f.ends_with(".db");
    let copy = w.files(&copies).into_iter().find(is_copy);
    let copy = copies.join(copy.expect("a backup"));
    parked_end(&w);
    let note = Op::Tickets(TicketsOp::Note);
    let lost = Fault::TimeoutMaybe { applied: false };
    let first = w.serve_with(site(600), |f: Faulty<_>| f.on(note, lost).times(1));
    let r = w.poll();
    has(&r.out, "may have been made");
    drop(first);

    // Three days on.
    let file = tehas_core::owed::path(&w.home, 8);
    let mut kept: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let old = &mut kept[0];
    for at in ["started", "since", "ended"] {
        if let Some(t) = old[at].as_i64() {
            old[at] = json!(t - 3 * 86_400);
        }
    }
    std::fs::write(&file, kept.to_string()).unwrap();
    for f in ["tehas.db-wal", "tehas.db-shm"] {
        let _ = std::fs::remove_file(state.join(f));
    }
    std::fs::copy(&copy, state.join("tehas.db")).unwrap();
    assert_eq!(w.attempt(8), 0, "the copy is from before the cycle");
    w.t_ended(
        8,
        "alice",
        "approved",
        &[
            "--step",
            "develop",
            "--rc",
            "30",
            "--cap",
            "verify-failed:develop",
            "--parked",
        ],
    );
    w.t_park(8, "verify-failed:develop", "99", &["--step", "develop"]);
    assert_eq!(w.attempt(8), 1, "the number came again");
    let now = tehas_core::time::now();
    let world = default_world().ticket(8, |t| {
        let t = t
            .title("Eight")
            .text("Words.")
            .mark(ATTENTION)
            .mark(QUESTION);
        t.note(
            99,
            tehas_ports::fake::FACTORY,
            At::new(now - 5),
            "The question of the new cycle.",
        )
    });
    let _served = re_serve(&w, &world);
    let out: String = (0..2).map(|_| w.poll().out).collect();
    let wrote: Vec<_> = world.wrote().into_iter().map(|w| w.what).collect();
    assert_eq!((wrote, w.calls("fake-start")), (vec![], "".into()), "{out}");
    assert_eq!(w.park_q(8), "99", "{out}");
    assert!(!file.exists(), "{out}");
}
