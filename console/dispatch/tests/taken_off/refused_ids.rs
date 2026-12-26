//! What a person gets whose approval comment does not count for the account it
//! names, or for its editor: how many replies, with which reason, and what the
//! log and the report say beside them.

use super::ids::{author, says, Id};
use super::ids_doubt::{held_for_accounts, newest};
use super::*;

/// The comment on issue 7: its writer, its editor where it was edited, and
/// whether the host has the id of alice on record.
#[derive(Clone, Copy, Debug)]
struct Said {
    by: (&'static str, Id),
    /// Some(None) for an editor the site does not name.
    edited: Option<Option<Id>>,
    recorded: bool,
}

const ALICE: Said = Said {
    by: ("alice", Id::Recorded),
    edited: None,
    recorded: true,
};

const AUTHOR: (&str, &str) = (
    "approval-comment-author",
    "the account that wrote it may not approve",
);
const ACCOUNT: (&str, &str) = (
    "approval-comment-account",
    "tehas could not tell that the account that wrote it is the one on its list",
);
const EDITED: (&str, &str) = (
    "approval-comment-edited",
    "An edited approval comment approves nothing",
);

/// Issue 7 with the comment and the millwright's label, on a host with
/// no room for a cycle.
fn shut_with(said: Said) -> (World, tehas_adapter_api::serve::Served, Fake) {
    let world = site(From::Comment, &[], &[(MILL, 700, true)]);
    let line = format!("Start #7 on {}", plan_sum_of("Seven", WORDS));
    says(&world, said.by, 600, &line);
    if let Some(editor) = said.edited {
        let editor = editor.map(|id| author(&world, "alice", id));
        world.edit_comment_as(&newest(&world).id, &line, editor);
    }
    let (w, served) = host(&world, From::Comment);
    w.limit(0, true, "", "industry: nothing waiting");
    if !said.recorded {
        std::fs::remove_file(Home::new(&w.home).state(Kept::AccountIds)).unwrap();
    }
    (w, served, world)
}

/// What a person got: the first reply on the issue, and what the polls said.
struct Got {
    w: World,
    world: Fake,
    _served: tehas_adapter_api::serve::Served,
    reply: String,
    shut: String,
    open: String,
}

/// Two polls with no room give one reply, with the line to copy, its key on
/// record and no command. The first poll with room takes the label off, which
/// is a second reply, about the label. Nothing starts.
#[track_caller]
fn answered(said: Said, (key, why): (&str, &str)) -> Got {
    let (w, served, world) = shut_with(said);
    let shut = w.poll().out + &w.poll().out;
    let replies = said_of(&world, 7);
    assert_eq!(replies.len(), 1, "{said:?}: {replies:?} {shut}");
    has(&replies[0], why);
    let line = format!("Start #7 on {}", plan_sum_of("Seven", WORDS));
    has(&replies[0], &line);
    let record = std::fs::read_to_string(Home::new(&w.home).approval_said(7)).unwrap();
    assert_eq!(record, key, "{said:?}");
    std::fs::remove_file(w.limit_file()).unwrap();
    let open = w.poll().out;
    let replies = said_of(&world, 7);
    assert_eq!(replies.len(), 2, "{said:?}: {replies:?} {open}");
    has(
        &replies[1],
        &format!("Tehas took `{READY}` off this issue."),
    );
    assert_eq!(w.started(), "", "{said:?}: {shut}{open}");
    let reply = replies[0].clone();
    Got {
        w,
        world,
        _served: served,
        reply,
        shut,
        open,
    }
}

/// The same for a comment that is refused for no account's sake: neither the
/// log nor the report says that an account does not count.
#[track_caller]
fn answered_plainly(said: Said, want: (&str, &str)) {
    let got = answered(said, want);
    let out = got.shut + &got.open;
    for word in ["--accept-id", "tehas update", "does not count"] {
        assert!(!out.contains(word), "{said:?}: {out}");
        assert!(!got.reply.contains(word), "{said:?}: {}", got.reply);
    }
    assert_eq!(held_for_accounts(&got.w), Vec::new(), "{said:?}: {out}");
}

/// A comment of a listed login that does not count for its id: every poll that
/// reads it says so in the log with the reason and what heals it, as of a
/// reply, and `tehas status` shows it. The reply on the issue says neither.
/// The poll after the label came off reads no comment, and status shows it no
/// longer.
#[track_caller]
fn doubted(said: Said, why: &str, clear: &str) -> String {
    let (w, _served, _world) = shut_with(said);
    let out = w.poll().out;
    let held = held_for_accounts(&w);
    assert_eq!(held.len(), 1, "{said:?}: {held:?} {out}");
    has(&held[0].0, why);
    has(&held[0].1, clear);
    let got = answered(said, ACCOUNT);
    let line = format!("WARN: #7: an approval comment of alice is there and does not count: {why}");
    assert_eq!(got.shut.matches(&line).count(), 2, "{said:?}: {}", got.shut);
    assert_eq!(got.open.matches(&line).count(), 1, "{said:?}: {}", got.open);
    has(&got.shut, clear);
    let out = format!("{}{}", got.shut, got.open);
    assert!(!out.contains("may not approve"), "{said:?}: {out}");
    assert_eq!(held_for_accounts(&got.w).len(), 1, "{said:?}: {out}");
    let out = got.w.poll().out;
    assert_eq!(held_for_accounts(&got.w), Vec::new(), "{said:?}: {out}");
    assert_eq!(said_of(&got.world, 7).len(), 2, "{said:?}: {out}");
    got.reply
}

fn with_no_id() -> String {
    let by = ("alice", Id::Missing);
    let why = "it came without a user id";
    let clear = "unless `tehas update` brings a newer adapter; or a listed person writes a new one";
    doubted(Said { by, ..ALICE }, why, clear)
}

fn with_another_id() -> String {
    let by = ("alice", Id::Another);
    let why = "it has another user id than the recorded one";
    let clear =
        "find out who has the login now: compare its user id with the one on an old comment that you know is theirs; only if it is the same person, run `tehas update --accept-id alice`";
    doubted(Said { by, ..ALICE }, why, clear)
}

fn with_none_on_record() -> String {
    let said = Said {
        recorded: false,
        ..ALICE
    };
    let why = "no user id is recorded for alice";
    doubted(said, why, "compare the login's user id with the one on an old comment that you know is theirs; if it is the same, run `tehas update`, which records it; if it is not, take the login out of `TEHAS_ALLOWED_LABELERS` before the next `tehas update`")
}

#[test]
fn an_approval_comment_with_no_id_is_said_with_its_reason_off_the_issue() {
    with_no_id();
}

#[test]
fn an_approval_comment_with_another_id_is_said_with_its_reason_off_the_issue() {
    with_another_id();
}

#[test]
fn an_approval_comment_of_a_login_with_no_id_on_record_is_said_with_its_reason_off_the_issue() {
    with_none_on_record();
}

/// The reply is public: it is the same text for all three, with no command, no
/// user id and no word on which of them it was.
#[test]
fn the_reply_to_a_doubted_approval_comment_does_not_tell_which_doubt_it_is() {
    let replies = [with_no_id(), with_another_id(), with_none_on_record()];
    assert_eq!(replies[0], replies[1]);
    assert_eq!(replies[0], replies[2]);
    let line = line_for(WORDS);
    let next = format!(
        "After that is settled, tehas takes this comment by itself while `{READY}` is on; \
         put the label on again if tehas took it off. \
         Write a new comment only if the title or the text has changed since, \
         or if somebody else took the label off. \
         It holds only the line at the end and nothing else. \
         That line is for the title and the text as they were when tehas wrote this: \
         if they have changed after it, work out its sum anew, \
         as the manual says under \"Approving with a comment\". {line}"
    );
    assert!(
        replies[0].ends_with(&next),
        "{next} ends not: {}",
        replies[0]
    );
    let known = uid("alice").to_string();
    for word in [
        "--accept-id",
        "tehas update",
        "user id",
        "another",
        "differ",
        "record",
        "may not approve",
        "alice",
        "990001",
        &known,
    ] {
        assert!(!replies[0].contains(word), "{word}: {}", replies[0]);
    }
}

/// Each poll is a process of its own, so what was told is known from the record
/// on disk alone. The same comment gets no second reply when its reason moves
/// from one to the next, and the log has each.
#[test]
fn a_doubted_approval_comment_is_answered_once_whatever_its_reason_moves_to() {
    let (w, _served, world) = shut_with(ALICE);
    let ids = Home::new(&w.home).state(Kept::AccountIds);
    let other = format!("alice 990001\n{FACTORY} {}\n", uid(FACTORY));
    for (record, why) in [
        (None, "no user id is recorded for alice"),
        (Some(other.as_str()), "it has another user id than"),
        (None, "no user id is recorded for alice"),
    ] {
        match record {
            None => std::fs::remove_file(&ids).unwrap(),
            Some(text) => std::fs::write(&ids, text).unwrap(),
        }
        for _ in 0..2 {
            let out = w.poll().out;
            has(&out, why);
            let replies = said_of(&world, 7);
            assert_eq!(replies.len(), 1, "{why}: {replies:?} {out}");
        }
    }
    let by = ("alice", Id::Missing);
    let (none, _served, bare) = shut_with(Said { by, ..ALICE });
    let ids = Home::new(&none.home).state(Kept::AccountIds);
    has(&none.poll().out, "it came without a user id");
    std::fs::remove_file(&ids).unwrap();
    let out = none.poll().out;
    assert_eq!(said_of(&bare, 7).len(), 1, "{out}");
}

/// A stranger's newer copy of the line takes nothing from the answer to the
/// listed login's.
#[test]
fn a_strangers_copy_does_not_hide_a_doubted_approval_comment() {
    let by = ("alice", Id::Missing);
    let (w, _served, world) = shut_with(Said { by, ..ALICE });
    let line = format!("Start #7 on {}", plan_sum_of("Seven", WORDS));
    says(&world, ("carol", Id::Recorded), 300, &line);
    let out = w.poll().out;
    let replies = said_of(&world, 7);
    assert_eq!(replies.len(), 1, "{replies:?} {out}");
    has(&replies[0], ACCOUNT.1);
    has(&out, "an approval comment of alice is there");
}

/// An app with a listed person's name is somebody else: it gets a stranger's
/// words, and nothing asks anybody to accept its id.
#[test]
fn an_app_with_a_listed_persons_name_is_answered_as_a_stranger() {
    let world = site(From::Comment, &[], &[(MILL, 700, true)]);
    let mut by = author(&world, "alice", Id::Another);
    by.kind = tehas_ports::AccountKind::Bot;
    let line = format!("Start #7 on {}", plan_sum_of("Seven", WORDS));
    let world = world.blueprint(7, |b| b.comment_as(by, &line));
    let (w, _served) = host(&world, From::Comment);
    w.limit(0, true, "", "industry: nothing waiting");
    let out = w.poll().out;
    let replies = said_of(&world, 7);
    assert_eq!(replies.len(), 1, "{replies:?} {out}");
    has(&replies[0], AUTHOR.1);
    assert!(!out.contains("--accept-id"), "{out}");
    assert_eq!(held_for_accounts(&w), Vec::new(), "{out}");
}

/// An issue that starts on its epic's approval waits for no comment: the
/// report holds nothing of it.
#[test]
fn a_doubted_comment_holds_no_issue_that_starts_on_its_epic() {
    let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
    let line = format!("Start #7 on {}", plan_sum_of("Seven", WORDS));
    says(&world, ("alice", Id::Missing), 300, &line);
    let (w, _served) = host_of(&world, &[From::Epic, From::Comment]);
    let out = w.poll().out;
    assert_eq!(w.started(), "7 ", "{out}");
    has(&out, "an approval comment of alice is there");
    assert_eq!(held_for_accounts(&w), Vec::new(), "{out}");
}

#[test]
fn an_approval_comment_edited_by_nobody_named_is_answered_as_edited() {
    let edited = Some(None);
    answered_plainly(Said { edited, ..ALICE }, EDITED);
}

#[test]
fn an_approval_comment_edited_under_another_id_is_answered_as_edited() {
    let edited = Some(Some(Id::Another));
    answered_plainly(Said { edited, ..ALICE }, EDITED);
}

/// A login that is on no list keeps the words that say so.
#[test]
fn an_approval_comment_of_a_login_not_on_the_list_is_answered_as_a_strangers() {
    for id in [Id::Recorded, Id::Missing] {
        let by = ("carol", id);
        answered_plainly(Said { by, ..ALICE }, AUTHOR);
    }
}

/// The id recorded since, as `tehas update` does, the same comment starts the
/// issue where no poll had room in between. One that had took the label off,
/// and the comment alone starts nothing then.
#[test]
fn an_approval_comment_starts_the_issue_once_the_id_is_on_record_if_the_label_is_there() {
    for room in [false, true] {
        let (w, _served, world) = shut_with(ALICE);
        let ids = Home::new(&w.home).state(Kept::AccountIds);
        let kept = std::fs::read(&ids).unwrap();
        std::fs::remove_file(&ids).unwrap();
        if room {
            std::fs::remove_file(w.limit_file()).unwrap();
        }
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{room}: {out}");
        assert_eq!(said_of(&world, 7).len(), 1 + usize::from(room), "{out}");
        std::fs::write(&ids, kept).unwrap();
        if !room {
            std::fs::remove_file(w.limit_file()).unwrap();
        }
        let out = w.poll().out;
        assert_eq!(w.started(), if room { "" } else { "7 " }, "{room}: {out}");
    }
}

/// The record of ids after `tehas update`, with the factory under the id that
/// the fake takes a label off by.
fn healed() -> String {
    let ours = tehas_ports::fake::FACTORY_ID;
    format!("alice {}\n{FACTORY} {ours}\n", uid("alice"))
}

/// `who` puts the label on issue 7, or takes it off, after all that is there
/// and after every start until now.
fn turned(world: &Fake, who: &str, on: bool) {
    let ready = Mark::Act(Act::Approve);
    let now = tehas_core::time::now().max(world.clock().now().secs());
    let at = now + 1;
    world.clock().set(At::new(at));
    let mut e = credited_mark(world, ready.clone(), who, at, READY_PIN);
    if !on {
        e.what = Happened::Unmarked(ready.clone());
    }
    world.clone().ticket(7, |t| t.mark(ready).seeded(e));
}

/// The line that approves issue 7 with this text.
fn line_for(text: &str) -> String {
    format!("Start #7 on {}", plan_sum_of("Seven", text))
}

/// A new comment of alice that holds `line` alone.
fn approved_anew(world: &Fake, line: &str) {
    let by = author(world, "alice", Id::Recorded);
    let _ = world.clone().blueprint(7, |b| b.comment_as(by, line));
}

/// What the reply says of the comment: once the id is on record the old one
/// starts the issue as soon as the label is on again, whoever put it on, if
/// tehas had taken it off. It starts it once: with the label on another time
/// nothing starts before a new comment.
#[test]
fn the_same_approval_comment_starts_the_issue_once_when_the_label_is_put_on_again() {
    for who in ["carol", MILL] {
        let (w, _served, world) = shut_with(ALICE);
        std::fs::remove_file(w.limit_file()).unwrap();
        let ids = Home::new(&w.home).state(Kept::AccountIds);
        std::fs::remove_file(&ids).unwrap();
        let out = w.poll().out;
        has(
            &said_of(&world, 7).concat(),
            &format!("Tehas took `{READY}` off this issue."),
        );
        std::fs::write(&ids, healed()).unwrap();
        let out = out + &w.poll().out;
        assert_eq!(w.started(), "", "{who}: {out}");
        turned(&world, who, true);
        let out = w.poll().out;
        assert_eq!(w.started(), "7 ", "{who}: {out}");
        turned(&world, who, true);
        let out = w.poll().out + &w.poll().out;
        assert_eq!(w.started(), "7 ", "{who}: {out}");
        has(
            &said_of(&world, 7).concat(),
            "a used comment approves nothing again",
        );
        turned(&world, who, true);
        approved_anew(&world, &line_for(WORDS));
        let out = w.poll().out;
        assert_eq!(w.started(), "7 7 ", "{who}: {out}");
    }
}

/// Somebody else than tehas took the label off and put it on again: that ends
/// the old comment, though the id is on record by then, and a new one starts
/// the issue.
#[test]
fn a_new_approval_comment_is_needed_once_somebody_else_took_the_label_off() {
    for who in ["carol", MILL] {
        let (w, _served, world) = shut_with(ALICE);
        let ids = Home::new(&w.home).state(Kept::AccountIds);
        std::fs::remove_file(&ids).unwrap();
        w.poll();
        let replies = said_of(&world, 7);
        assert_eq!(replies.len(), 1, "{who}: {replies:?}");
        has(&replies[0], ACCOUNT.1);
        turned(&world, who, false);
        turned(&world, who, true);
        std::fs::write(&ids, healed()).unwrap();
        std::fs::remove_file(w.limit_file()).unwrap();
        let out = w.poll().out + &w.poll().out;
        assert_eq!(w.started(), "", "{who}: {out}");
        turned(&world, who, true);
        approved_anew(&world, &line_for(WORDS));
        let out = w.poll().out;
        assert_eq!(w.started(), "7 ", "{who}: {out}");
    }
}

/// The text changed after the reply: the line that the reply gave starts
/// nothing, and the one with the sum of the new text starts the issue, once.
#[test]
fn the_line_of_the_reply_starts_nothing_once_the_text_has_changed_after_it() {
    let (w, _served, world) = shut_with(ALICE);
    let ids = Home::new(&w.home).state(Kept::AccountIds);
    std::fs::remove_file(&ids).unwrap();
    w.poll();
    let replies = said_of(&world, 7);
    assert_eq!(replies.len(), 1, "{replies:?}");
    has(&replies[0], ACCOUNT.1);
    let given = &replies[0][replies[0].rfind("Start #7 on ").unwrap()..];
    assert_eq!(given, line_for(WORDS));
    std::fs::write(&ids, healed()).unwrap();
    std::fs::remove_file(w.limit_file()).unwrap();
    let _ = world
        .clone()
        .ticket(7, |t| t.text(&with_spec("Other words.")));
    turned(&world, "carol", true);
    approved_anew(&world, given);
    let out = w.poll().out + &w.poll().out;
    assert_eq!(w.started(), "", "{out}");
    turned(&world, "carol", true);
    approved_anew(&world, &line_for(&with_spec("Other words.")));
    let out = w.poll().out;
    assert_eq!(w.started(), "7 ", "{out}");
    turned(&world, "carol", true);
    let out = w.poll().out + &w.poll().out;
    assert_eq!(w.started(), "7 ", "{out}");
}

/// What the replies to a refused approval comment tell a person to do starts
/// the issue: the new comment, and the label where tehas took it off.
#[test]
fn doing_what_the_reply_to_a_refused_approval_comment_says_starts_the_issue() {
    let stranger = ("mallory", Id::Recorded);
    for what in ["edited", "used", "author"] {
        for who in ["carol", MILL] {
            let case = format!("{what} {who}");
            let world = site(From::Comment, &[], &[(who, 700, true)]);
            let by = if what == "author" { stranger } else { ALICE.by };
            says(&world, by, 600, &line_for(WORDS));
            let id = newest(&world).id;
            if what == "edited" {
                let by = author(&world, "alice", Id::Recorded);
                world.edit_comment_as(&id, &line_for(WORDS), by);
            }
            if what == "used" {
                let mark = tehas_core::approval::used_mark_text(num_id(&id).as_str());
                let mut ours = author(&world, FACTORY, Id::Recorded);
                let id = tehas_ports::fake::FACTORY_ID.to_string();
                ours.id = Some(tehas_ports::AccountId::new(id));
                let _ = world.clone().blueprint(7, |b| b.comment_as(ours, &mark));
            }
            let (w, _served) = host(&world, From::Comment);
            // The host knows its own account, as after an update.
            std::fs::write(Home::new(&w.home).state(Kept::AccountIds), healed()).unwrap();
            w.poll();
            let said = said_of(&world, 7).concat();
            has(
                &said,
                &format!("while `{READY}` is off: put the label on again if tehas took it off."),
            );
            has(&said, &format!("Tehas took `{READY}` off this issue."));
            approved_anew(&world, &line_for(WORDS));
            let out = w.poll().out;
            assert_eq!(w.started(), "", "{case}: {out}");
            turned(&world, who, true);
            let out = w.poll().out;
            assert_eq!(w.started(), "7 ", "{case}: {out}");
        }
    }
}
