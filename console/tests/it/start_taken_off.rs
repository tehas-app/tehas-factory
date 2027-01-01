//! `tehas start` on an issue whose approval was taken off it: refused with 1
//! and one line, which programs on the host show to a person, until an
//! account that may authorise work approves the issue anew. An issue that
//! had no approval taken off is approved as any other.

use crate::common;

use common::*;
use tehas_core::home::State;
use tehas_core::label_pins::{self, GRANTING};
use tehas_ports::fake::World as Site;
use tehas_ports::{
    Account, AccountId, AccountKind, Act, At, EventId, Happened, Login, Mark, MarkId, Realm,
    TicketEvent,
};

const READY: Mark = Mark::Act(Act::Approve);
const PIN: &str = "LA_act:approve";
const BOT: &str = "tehas-bot[bot]";

/// The ready label of issue 12 put on, or taken off, by `who`.
type Turn = (&'static str, bool);

const BLOCK: Mark = Mark::Act(Act::Block);
const BLOCK_PIN: &str = "LA_act:block";

/// What a run is given beside the ready label's turns.
#[derive(Clone, Copy)]
struct Given<'a> {
    pinned: bool,
    timed: bool,
    /// The factory's own login is known.
    login: bool,
    /// Turns of the blocked label, each at its second after the first.
    blocked: &'a [(&'static str, i64, bool)],
    /// A program manages the host.
    managed: bool,
    held: Held,
}

/// The hold comment on issue 12, 90 seconds after the first turn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    No,
    /// By this account, which the site knows by this right.
    By(&'static str, tehas_ports::Standing),
    /// The comments cannot be read.
    Unread,
}

const USUAL: Given = Given {
    pinned: true,
    timed: true,
    login: true,
    blocked: &[],
    managed: false,
    held: Held::No,
};

/// `tehas start 12` over the ready label's `turns`, a minute apart, with
/// the label pinned or not. The run, and whether the approval is on record.
fn start(turns: &[Turn], given: Given) -> (Run, bool) {
    let w = World::new("start-taken-off");
    w.store_home();
    w.minimal(match given.managed {
        true => &["TEHAS_MANAGER_NAME=industry"],
        false => &[],
    });
    if given.login {
        w.home_file(State::BotLogin.relative(), &format!("{BOT}\n"));
    } else {
        std::fs::remove_file(w.at().state(State::BotLogin)).unwrap();
    }
    if given.pinned {
        let pins = [
            (GRANTING[0].to_string(), PIN.to_string()),
            (GRANTING[3].to_string(), BLOCK_PIN.to_string()),
        ];
        label_pins::save(&w.home, &pins.into()).unwrap();
    }
    let event = |mark: Mark, pin: &str, who: &str, at: i64, on: bool| {
        let what = if on {
            Happened::Marked
        } else {
            Happened::Unmarked
        };
        let mut by = Account::new(Realm::CodeHost, Login::new(who), AccountKind::Person);
        by.id = Some(AccountId::new(uid(who).to_string()));
        let mut e = TicketEvent::new(what(mark));
        e.by = Some(by);
        e.at = given.timed.then(|| At::new(1_760_000_000 + at));
        e.mark_id = Some(MarkId::new(pin));
        e.event_id = Some(EventId::new(
            format!("LE_{pin}_{at}_{on}").replace(':', "_"),
        ));
        e
    };
    let events = turns.iter().enumerate();
    let events = events.map(|(i, (who, on))| event(READY, PIN, who, 60 * i as i64, *on));
    let blocked = given.blocked.iter();
    let blocked = blocked.map(|(who, at, on)| event(BLOCK, BLOCK_PIN, who, *at, *on));
    // The repository's labels are those an issue carries.
    let old = Site::new().ticket(900, |t| {
        let t = t.title("Old").mark(READY).mark(BLOCK);
        t.closed(tehas_ports::CloseReason::NotPlanned)
    });
    let site = old.ticket(12, |t| {
        let t = t.title("A title").text("Words.");
        let t = events.fold(t, |t, e| t.seeded(e));
        blocked.fold(t, |t, e| t.seeded(e))
    });
    let site = match given.held {
        Held::No => site,
        Held::Unread => {
            site.fail_comments(12);
            site
        }
        Held::By(who, right) => {
            let site = site.with_account(who, AccountKind::Person, right);
            let mut by = site.account(who, Realm::CodeHost);
            if who == "alice" {
                by.id = Some(AccountId::new(uid(who).to_string()));
            }
            let clock = site.clock();
            clock.set(At::new(1_760_000_090));
            let hold = format!("<!-- {} by=x -->", tehas_core::issue_hold::HOLD);
            let site = site.blueprint(12, |b| b.comment_as(by, &hold));
            clock.set(At::new(tehas_core::time::now()));
            site
        }
    };
    let _stand = w.serve_keeping_gh(site);
    // As bin/tehas runs it, under the instance's settings.
    let typed = |words: &str| {
        w.sh(&format!(
            "'{}' run '{}' \"$EUID\" \"$BASH\" tehas start 12 {words}",
            w.console().display(),
            w.home.join("libexec").display()
        ))
    };
    let r = typed("");
    let waits = typed("--clear");
    let on_record = waits.out.contains("withdrew the host's approval of #12");
    assert!(w.at().state(State::StoreDb).exists());
    (r, on_record)
}

#[test]
fn an_approval_taken_off_refuses_the_host_s_with_1_and_one_line() {
    for turns in [
        &[("alice", true), ("alice", false)][..],
        &[(BOT, true), ("alice", false)],
        &[("alice", true), ("mallory", false)],
        &[("alice", true), ("alice", false), ("mallory", true)],
        &[
            ("alice", true),
            ("alice", false),
            ("mallory", true),
            ("mallory", false),
        ],
        &[("alice", true), ("alice", false), (BOT, true), (BOT, false)],
    ] {
        let (r, on_record) = start(turns, USUAL);
        assert_eq!(r.rc, 1, "{turns:?}: {}", r.out);
        assert_eq!(r.out.trim_end().lines().count(), 1, "{turns:?}: {}", r.out);
        has(&r.out, "tehas start: ");
        has(
            &r.out,
            "somebody on the allowed list who may set labels here",
        );
        has(&r.out, "nothing was recorded");
        assert!(!on_record, "{turns:?}");
    }
}

/// The label the factory took off as it started the issue is no approval
/// taken off, and neither is one that approved nothing.
#[test]
fn an_issue_that_had_no_approval_taken_off_is_approved_as_before() {
    for turns in [
        &[][..],
        &[("alice", true)],
        &[("alice", true), (BOT, false)],
        &[(BOT, true), (BOT, false)],
        &[("mallory", true), ("mallory", false)],
        &[("mallory", true), ("alice", false)],
        &[("alice", true), ("alice", false), ("alice", true)],
        &[
            ("alice", true),
            ("alice", false),
            ("alice", true),
            (BOT, false),
        ],
    ] {
        let (r, on_record) = start(turns, USUAL);
        assert_eq!(r.rc, 0, "{turns:?}: {}", r.out);
        assert!(on_record, "{turns:?}");
    }
    let turns = [("alice", true), ("alice", false)];
    let unpinned = Given {
        pinned: false,
        ..USUAL
    };
    assert_eq!(start(&turns, unpinned).0.rc, 0, "no label is pinned");
}

#[test]
fn a_history_that_could_not_be_read_records_nothing() {
    let untimed = Given {
        timed: false,
        ..USUAL
    };
    let (r, on_record) = start(&[("alice", true), (BOT, false)], untimed);
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(r.out.trim_end().lines().count(), 1, "{}", r.out);
    has(&r.out, "could not be read");
    has(&r.out, "nothing was recorded");
    assert!(!on_record);
}

/// Without the factory's own login its removals look like a person's: a
/// doubt, which records nothing and says what is missing. An issue no label
/// was taken off is approved.
#[test]
fn an_unknown_login_of_the_factory_s_own_records_nothing_after_a_removal() {
    let unknown = Given {
        login: false,
        ..USUAL
    };
    let (r, on_record) = start(&[("alice", true), (BOT, false)], unknown);
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(r.out.trim_end().lines().count(), 1, "{}", r.out);
    has(
        &r.out,
        "neither TEHAS_BOT_LOGIN nor state/github/login names it",
    );
    has(&r.out, "nothing was recorded");
    assert!(!on_record);
    assert_eq!(start(&[("alice", true)], unknown).0.rc, 0);
}

/// The two labels that approve stand in for each other. Ready goes on at 0
/// and off at 60: blocked put on beside it or in its place approves, and a
/// Hold that takes both off ends either.
#[test]
fn a_swap_for_blocked_is_no_withdrawal_and_a_hold_of_both_is_one() {
    let swap = [("alice", true), ("alice", false)];
    let back = [&swap[..], &[(BOT, true), ("alice", false)]].concat();
    for at in [59, 60, 61] {
        let on = ("alice", at, true);
        for (turns, blocked, rc) in [
            (&swap[..], &[on][..], 0),
            // The start on blocked took it off.
            (&swap, &[on, (BOT, 100, false)], 0),
            // Ready came back after that start, and she took it off.
            (&back, &[on, (BOT, 100, false)], 1),
            // Hold, and a Release after it.
            (&swap, &[on, ("alice", 62, false)], 1),
            (&swap, &[on, ("alice", 62, false), ("alice", 63, true)], 0),
            (&swap, &[on, ("alice", 62, false), ("mallory", 63, true)], 1),
        ] {
            let (r, on_record) = start(turns, Given { blocked, ..USUAL });
            assert_eq!(r.rc, rc, "{turns:?} {blocked:?}: {}", r.out);
            assert_eq!(on_record, rc == 0, "{turns:?} {blocked:?}");
        }
    }
}

/// On a host that a program manages, a comment that holds the issue refuses
/// the host's approval as a removal does, by whose it is, until an allowed
/// account's label comes after it. Unread comments refuse it too.
#[test]
fn a_comment_that_holds_the_issue_refuses_the_host_s_with_1_and_one_line() {
    use tehas_ports::Standing::{Read, Triage};
    let anew = [(BOT, true), (BOT, false), ("alice", true)];
    for (turns, managed, held, rc) in [
        (&[][..], true, Held::By("alice", Read), 1),
        (&[], true, Held::By("carol", Triage), 1),
        (&[], true, Held::By("carol", Read), 0),
        (&[], true, Held::Unread, 1),
        (&[], true, Held::No, 0),
        (&[("alice", true)], true, Held::By("alice", Read), 1),
        (&anew, true, Held::By("alice", Read), 0),
        (&[], false, Held::By("alice", Read), 0),
    ] {
        let given = Given {
            managed,
            held,
            ..USUAL
        };
        let (r, on_record) = start(turns, given);
        assert_eq!(r.rc, rc, "{turns:?} {managed} {held:?}: {}", r.out);
        assert_eq!(on_record, rc == 0, "{turns:?} {managed} {held:?}");
        if rc == 1 {
            assert_eq!(r.out.trim_end().lines().count(), 1, "{}", r.out);
            has(
                &r.out,
                "somebody on the allowed list who may set labels here",
            );
            has(&r.out, "nothing was recorded");
        }
    }
}
