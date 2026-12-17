//! The first poll of 2.0 on a store of v1.4.0 (#2782): a question asked
//! before 2.0 goes off the record before its comment is touched, an old
//! comment already told is not told again, each open question is asked again
//! once in 2.0's words with its old comment told where it went, and an old
//! comment moved since the read is left alone while the decision stands. The
//! questions of the site answer from the ports' fake, served as the
//! operator's site; the store is the real one, made by v1.4.0 and migrated
//! as `tehas update` does.
//!
//! The old questions keep their body-sum revisions in the v1.4.0 rows, and a
//! re-ask edits its old comment at that revision: the served wrappers in
//! `common` hand the site's own revision to an edit whose text still sums as
//! it was read, and keep the sent sum when the text moved, which the site
//! answers as changed. A note the poll posts answers by a number, as a host
//! gives its comments.

mod common;

use common::{bot_by_login, has, no_pinned_tool_ran, said_of, served_world, World};
use serde_json::json;
use std::fs;
use tehas_core::question::{q_text, question_marker, superseded};
use tehas_ports::{At, Body, CommentId, Mark, Marker, MarkerEdit, Revision, Site, State, Write};

/// #21's park question as tehas v1.4.0 posted it.
fn old_park() -> String {
    format!(
        "Tehas cycle stopped without a pull request: status `failed`, last step `develop`.\n\n- [ ] Retry with the issue text only\n- [ ] Leave it parked\n\nTick one box, or reply in a comment.\n\n{}",
        question_marker("park", 21, 1)
    )
}

/// #22's planning question as tehas v1.4.0 posted it.
fn old_plan() -> String {
    format!(
        "Adopt?\n\n- [ ] Adopt all\n  Apply all five\n- [ ] Change some\n- [ ] End this planning session\n\nTick one box, or reply in a comment.\n\n{}",
        question_marker("plan", 22, 1)
    )
}

/// The questions the poll asked on issue `n`: journal notes with the
/// question's marker typed beside their text.
fn questions(w: &World, n: u64) -> usize {
    w.writes_of(n)
        .iter()
        .filter(|x| {
            matches!(x, Write::TicketNote { markers, .. }
                if markers.iter().any(|m| matches!(m, Marker::Question { .. })))
        })
        .count()
}

/// The edit that tells the old comment `old` of #n, whose text was `body`,
/// that it is superseded by `new`: made at the revision the poll read, its
/// markers kept, as the journal keeps it.
fn supersede(n: u64, old: u64, body: &str, new: Option<u64>) -> Write {
    let edit = Write::EditComment {
        id: CommentId::new(old.to_string()),
        body: Body::Text(format!(
            "{}\n\n{}",
            q_text(body, n).unwrap(),
            superseded(new)
        )),
        markers: MarkerEdit::default(),
        since: Revision::new(tehas_core::approval::body_sum(body)),
    };
    tehas_core::journal::kept(&edit).unwrap()
}

/// The edits of comments the journal holds for #n, with their rows' states.
fn edits(w: &World, n: u64) -> Vec<(Write, String)> {
    w.sent(n)
        .into_iter()
        .filter(|(write, _)| matches!(write, Write::EditComment { .. }))
        .collect()
}

/// The texts of the edits the served fake took of comment `id`, oldest
/// first: what `edited` reads of the gh stub, read of the ports' fake.
fn edited_of(world: &tehas_ports::fake::World, id: u64) -> Vec<String> {
    let id = CommentId::new(id.to_string());
    world
        .wrote()
        .into_iter()
        .filter_map(|x| match x.what {
            Write::EditComment {
                id: at,
                body: Body::Text(t),
                ..
            } if at == id => Some(t),
            _ => None,
        })
        .collect()
}

/// The comment id the site gave the question of #n the store now waits on:
/// what `post-id-<n>` named in the world of gh, read of the store now.
fn posted(w: &World, n: u64) -> u64 {
    let q = &w.row(&["question-show", &n.to_string()])["question"];
    match &q["comment"] {
        serde_json::Value::String(s) => s.parse().expect("a numeric posted id"),
        v => v.as_i64().expect("a posted id") as u64,
    }
}

/// The upgraded home, asking #21 and #22, their old comments in place: the
/// site as the upgrade found it, and the store made by v1.4.0 and migrated.
/// The fake is one world under its clones: keep the returned site to ask
/// what it took.
fn asking(
    name: &str,
    park: &str,
) -> (
    World,
    tehas_adapter_api::serve::Served,
    tehas_ports::fake::World,
) {
    // #7 and #8 are the issues the v1.4.0 rows of the store name: their reads
    // must answer, as the stubs answered every number in the world of gh.
    let world = tehas_ports::fake::World::new()
        .named("acme/widget")
        .ticket(7, |t| t.title("Seven").text("Words."))
        .ticket(8, |t| t.title("Eight").text("Words."))
        .ticket(21, |t| {
            t.title("Stopped")
                .text("Make it fast.")
                .mark(Mark::State(State::Question))
                .note(2101, "factory", At::new(tehas_core::time::now() - 60), park)
        })
        .ticket(22, |t| {
            t.title("Planned")
                .text("Faster search.")
                .mark(Mark::State(State::Question))
                .note(
                    2201,
                    "factory",
                    At::new(tehas_core::time::now() - 60),
                    &old_plan(),
                )
        });
    let (w, served) = served_world(&world, name, 1);
    bot_by_login(&w);
    // The served fake hands the factory's own account to the bot's writes,
    // and only that account may edit a comment. The bot's login is set to
    // it, so the old questions read as the bot's and the bot may edit them.
    fs::write(
        tehas_core::home::Home::new(&w.home).state(tehas_core::home::State::BotLogin),
        "factory[bot]\n",
    )
    .unwrap();
    upgraded(&w);
    w.clear_calls();
    (w, served, world)
}

/// The home's store made by v1.4.0, with a retry ticked and the two
/// questions open, then migrated as `tehas update` does.
fn upgraded(w: &World) {
    let state = tehas_core::home::Home::new(&w.home).state_dir();
    for f in ["tehas.db", "tehas.db-wal", "tehas.db-shm"] {
        let _ = fs::remove_file(state.join(f));
    }
    let c = rusqlite::Connection::open(state.join("tehas.db")).unwrap();
    c.pragma_update(None, "journal_mode", "WAL").unwrap();
    c.execute_batch(include_str!("../../store/tests/fixtures/store-v1.4.0.sql"))
        .unwrap();
    c.execute_batch(include_str!(
        "../../store/tests/fixtures/store-v1.4.0-open.sql"
    ))
    .unwrap();
    c.execute_batch("UPDATE meta SET value = 'acme/widget' WHERE key = 'repo';")
        .unwrap();
    drop(c);
    use std::os::unix::fs::PermissionsExt;
    for f in ["tehas.db", "tehas.db-wal", "tehas.db-shm"] {
        let _ = fs::set_permissions(state.join(f), fs::Permissions::from_mode(0o600));
    }
    let backup = state.join("backup");
    fs::create_dir_all(&backup).unwrap();
    fs::set_permissions(&backup, fs::Permissions::from_mode(0o700)).unwrap();
    w.store_ok(&[
        "migrate",
        "--backup",
        backup.to_str().unwrap(),
        "--version",
        "v2.0.0",
        "--commit",
        "0123456789abcdef0123456789abcdef01234567",
        "--instance",
        "instance",
        "--repo",
        "acme/widget",
    ]);
}

/// A stop of before 2.0 that offered no retry is not asked again: 2.0 asks
/// nothing of it. Its comment is told it is closed, and it goes off the
/// record.
#[test]
fn a_stop_that_offered_no_retry_is_closed_and_not_asked_again() {
    let park = old_park().replace("- [ ] Retry with the issue text only\n", "");
    let (w, served, world) = asking("reask-none", &park);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    // 2.0 asks nothing of it: no new question was posted.
    assert_eq!(questions(&w, 21), 0, "{:?}", w.writes_of(21));
    // The site took the one edit that says it is closed; the gh stub's
    // PATCH lines become the edit the fake kept.
    let told = edited_of(&world, 2101);
    assert_eq!(told.len(), 1, "{told:?}");
    has(&told[0], &format!("\n\n{}", superseded(None)));
    assert_eq!(
        edits(&w, 21),
        [(supersede(21, 2101, &park, None), "done".to_string())]
    );
    let k = w.row(&["question-known", "21", "--id", "2101"]);
    assert_eq!(k["recorded"], json!(false), "{k}");
    assert_eq!(w.row(&["question-show", "21"])["question"], json!(null));
    // It waits on no question any more.
    assert!(
        w.changes(21, &[common::Part::Off(Mark::State(State::Question))]),
        "{:?}",
        w.writes_of(21)
    );
    // The next poll, with the old comment as it now reads, does nothing.
    w.clear_calls();
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.notes(21), 0, "{:?}", w.writes_of(21));
    assert_eq!(edited_of(&world, 2101).len(), 1, "it was told again");
    assert!(w.writes_of(21).is_empty(), "{:?}", w.writes_of(21));
    no_pinned_tool_ran(&w);
    drop(served);
}

/// The old question goes off the record before its comment is edited: a
/// withdrawal the store refuses edits nothing, poll after poll, so the closing
/// line is never added twice; and an old comment that already ends in it is
/// not edited again.
#[test]
fn a_withdrawal_that_fails_edits_nothing_and_a_closed_comment_is_not_edited_again() {
    let park = old_park().replace("- [ ] Retry with the issue text only\n", "");
    let (w, served, world) = asking("reask-withdraw", &park);
    w.store_answers("question-answered 21", 1, "store: busy the database", 0);
    for _ in 0..2 {
        w.clear_calls();
        let r = w.poll();
        has(
            &r.out,
            "WARN: the old question of #21 could not be taken off the record",
        );
        // Nothing of the comment was edited, on the site or in the journal.
        assert!(edited_of(&world, 2101).is_empty(), "the site was edited");
        assert_eq!(edits(&w, 21), []);
        no_pinned_tool_ran(&w);
    }
    drop(served);
    let closed = format!("{park}\n\n{}", superseded(None));
    let (w, served, world) = asking("reask-closed", &closed);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(
        edited_of(&world, 2101).is_empty(),
        "the closed comment was edited"
    );
    assert_eq!(
        w.row(&["question-known", "21", "--id", "2101"])["recorded"],
        json!(false)
    );
    no_pinned_tool_ran(&w);
    drop(served);
}

#[test]
fn the_first_poll_asks_each_open_question_again_once_and_tells_the_old_comment() {
    let (w, served, world) = asking("reask", &old_park());
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    for (n, old) in [(21u64, 2101u64), (22, 2201)] {
        // The new question, posted once through the ports, kept by the
        // number the site answered: the store names it, where the world of
        // gh read it from post-id-<n>.
        let new = posted(&w, n);
        assert_eq!(questions(&w, n), 1, "{:?}", w.writes_of(n));
        has(
            &r.out,
            &format!("asked #{n}'s question again in the words of 2.0 (comment {old} superseded)"),
        );
        // The old comment, as it was, with the one line that says where it went.
        let told = edited_of(&world, old);
        assert_eq!(told.len(), 1, "{told:?}");
        has(&told[0], &format!("\n\n{}", superseded(Some(new))));
        // Through the code host, at the revision read, its markers kept.
        let body = if n == 21 { old_park() } else { old_plan() };
        assert_eq!(
            edits(&w, n),
            [(supersede(n, old, &body, Some(new)), "done".to_string())]
        );
        // The site keeps the text of the comment and the one line beside
        // it, the marker of the old question in the journal's row of the
        // edit above, as the journal keeps it: the text a person reads, the
        // marker the ports carry beside it.
        assert_eq!(
            told[0],
            format!("{}\n\n{}", q_text(&body, n).unwrap(), superseded(Some(new)))
        );
        // The old one is off the record.
        let k = w.row(&["question-known", &n.to_string(), "--id", &old.to_string()]);
        assert_eq!(k["recorded"], json!(false), "{k}");
    }
    let said = |n: u64, text: &str| said_of(&world, n).iter().any(|b| b.contains(text));
    assert!(said(
        21,
        "Reply in a comment with the word of one of these:"
    ));
    assert!(said(
        22,
        "Reply in a comment with the number of one of these, or answer in your own words:"
    ));
    // The new ones are on record, unmarked, the stop's with what it offers,
    // each with a number of the store's after those of the old ones.
    let q = w.row(&["question-show", "21"])["question"].clone();
    assert_eq!(q["offers"], json!(["retry-text", "park"]), "{q}");
    assert!(q["id"].as_i64().is_some_and(|id| id > 2), "{q}");
    let k = w.row(&["question-known", "21", "--id", &posted(&w, 21).to_string()]);
    assert_eq!(
        (k["known"].clone(), k["reask"].clone()),
        (json!(true), json!(false)),
        "{k}"
    );
    let q = w.row(&["question-show", "22"])["question"].clone();
    assert!(q["id"].as_i64().is_some_and(|id| id > 2), "{q}");
    assert_eq!(
        w.row(&["question-known", "22", "--id", &posted(&w, 22).to_string()])["known"],
        json!(true)
    );
    // The next poll finds the new questions on the site as they were posted
    // and does nothing: there the world of gh wrote them back with
    // comments_of, and here the fake kept them when it took the posts.
    w.clear_calls();
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.notes(21) + w.notes(22), 0);
    assert_eq!(
        edited_of(&world, 2101).len() + edited_of(&world, 2201).len(),
        2,
        "an old comment was told again"
    );
    assert!(!r.out.contains("asked #"), "{}", r.out);
    no_pinned_tool_ran(&w);
    drop(served);
}

/// An old comment changed since the poll read it is a conflict: it is not
/// edited, the poll says so once, and what was decided stands: the new
/// question asked and on record, the old one off it.
#[test]
fn an_old_comment_changed_since_the_read_is_not_edited_and_the_decision_stands() {
    // The rcomment-2101.json override of the world of gh becomes the race
    // it stood for: the served site is one world the poll reads and writes,
    // so a thread of this test moves the comment's text as a person's edit
    // during the poll does, after the poll has read the old comment and
    // posted the new question (the write it makes to #21 is the signal) and
    // before it edits the old one. The served host compares the comment as
    // it now reads with the sum the poll sent and refuses it as changed,
    // which is the production adapter's compare-then-write.
    let changed = old_park().replace("Leave it parked", "Leave it parked, please");
    let (w, served, world) = asking("reask-stale", &old_park());
    let racer = {
        let world = world.clone();
        let changed = changed.clone();
        std::thread::spawn(move || {
            use std::time::{Duration, Instant};
            let key = tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(21).unwrap());
            let until = Instant::now() + Duration::from_secs(60);
            while !world.wrote().iter().any(|x| {
                matches!(&x.what, tehas_ports::Write::TicketNote { ticket, .. } if *ticket == key)
            }) {
                assert!(Instant::now() < until, "the poll never posted the new question");
                std::thread::yield_now();
            }
            let site = tehas_ports::fake::FakeSite::new(&world);
            let mut h = site
                .blueprint_writes(
                    &tehas_ports::Actor::Ours(tehas_ports::Scope::Full),
                    tehas_ports::Caller::new("test.reask"),
                )
                .expect("the writes open");
            let id = CommentId::new("2101");
            let (_, got) = h
                .comments_by_id(std::slice::from_ref(&id))
                .pop()
                .expect("the comment is there");
            let c = got.expect("the comment reads");
            h.edit_comment(&id, &changed, &MarkerEdit::default(), &c.revision)
                .expect("the move lands");
        })
    };
    let r = w.poll();
    racer.join().unwrap();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "WARN: the old question of #21 could not be told it is superseded",
    );
    let new21 = posted(&w, 21);
    assert_eq!(
        edits(&w, 21),
        [(
            supersede(21, 2101, &old_park(), Some(new21)),
            "failed".to_string()
        )]
    );
    // The site kept no edit that tells it superseded: the gh stub's PATCH
    // lines become the edits the fake took, and the move of the racer is
    // not that tell.
    assert!(
        edited_of(&world, 2101)
            .iter()
            .all(|b| !b.contains(&superseded(Some(new21)))),
        "{:?}",
        edited_of(&world, 2101)
    );
    assert_eq!(
        w.row(&["question-known", "21", "--id", "2101"])["recorded"],
        json!(false)
    );
    assert_eq!(
        w.row(&["question-known", "21", "--id", &new21.to_string()])["known"],
        json!(true)
    );
    // #22's comment, unchanged, is told.
    assert_eq!(edits(&w, 22).len(), 1);
    no_pinned_tool_ran(&w);
    drop(served);
}
