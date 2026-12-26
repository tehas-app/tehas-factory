//! The reply to an approval comment that approves nothing, at a poll with no
//! room for a cycle.

use super::held::{manage, said_by};
use super::*;
use serde_json::Value;
use tehas_ports::fake::FakeSite;
use tehas_ports::{Actor, BlueprintNo, Caller, CommentId, Scope, Site, ALL_MAX};

/// What is wrong with the approval comment on issue 7.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Comment {
    None,
    Good,
    Edited,
    Used,
    /// Carol's, who is not on the list.
    Stranger,
}

/// Issue 7, `tehas:ready` on it by carol, which approves nothing, and the comment.
fn with(what: Comment) -> Fake {
    commented_as(site(From::Comment, &[], &[("carol", 700, true)]), what)
}

/// `world` with the comment on issue 7.
fn commented_as(world: Fake, what: Comment) -> Fake {
    if what == Comment::None {
        return world;
    }
    let who = match what {
        Comment::Stranger => "carol",
        _ => "alice",
    };
    let by = credited(&world, who);
    let line = format!("Start #7 on {}", plan_sum_of("Seven", "Words."));
    let clock = world.clock();
    let now = clock.now();
    clock.set(At::new(now.secs() - 600));
    let world = world.blueprint(7, |b| b.comment_as(by, &line));
    clock.set(now);
    match what {
        Comment::Edited => {
            world.edit_comment_elsewhere(&id_of(&world), &line, who);
            world
        }
        Comment::Used => {
            let bot = credited(&world, FACTORY);
            let used = tehas_core::approval::used_mark_text(num_id(&id_of(&world)).as_str());
            world.blueprint(7, |b| b.comment_as(bot, &used))
        }
        _ => world,
    }
}

/// The id of the one comment on issue 7.
fn id_of(world: &Fake) -> CommentId {
    let site = FakeSite::new(world);
    let mut read = site
        .blueprints(&Actor::Ours(Scope::Full), Caller::new("test"))
        .unwrap();
    let all = read
        .comments(BlueprintNo::new(7).unwrap(), ALL_MAX)
        .unwrap();
    all.items()[0].id.clone()
}

fn told(world: &Fake) -> usize {
    let said = said_of(world, 7);
    said.iter()
        .filter(|s| s.contains("approval comment"))
        .count()
}

/// How many the last poll counts as waiting, and its whole demand without the
/// time.
fn demand(w: &World) -> (u64, String) {
    let text = std::fs::read_to_string(w.demand_file()).unwrap();
    let mut demand: Value = serde_json::from_str(&text).unwrap();
    demand.as_object_mut().unwrap().remove("time").unwrap();
    (demand["waiting"].as_u64().unwrap(), demand.to_string())
}

/// A host whose limit is 0, as a program that gives room on demand keeps it.
fn shut(world: &Fake) -> (World, tehas_adapter_api::serve::Served) {
    let (w, served) = host(world, From::Comment);
    w.limit(0, true, "", "industry: nothing waiting");
    (w, served)
}

#[test]
fn a_refused_approval_comment_is_answered_once_with_no_room_and_counts_as_no_demand() {
    let (none, _served) = shut(&with(Comment::None));
    none.poll();
    let line = format!("Start #7 on {}", plan_sum_of("Seven", "Words."));
    for (what, key, why) in [
        (
            Comment::Edited,
            "approval-comment-edited",
            "An edited approval comment approves nothing",
        ),
        (
            Comment::Used,
            "approval-comment-used",
            "a used comment approves nothing again",
        ),
        (
            Comment::Stranger,
            "approval-comment-author",
            "the account that wrote it may not approve",
        ),
    ] {
        let world = with(what);
        let (w, _served) = shut(&world);
        let first = w.poll().out;
        assert_eq!(told(&world), 1, "{what:?}: {first}");
        let said = said_of(&world, 7).join("\n");
        has(&said, why);
        has(&said, &line);
        let record = std::fs::read_to_string(Home::new(&w.home).approval_said(7)).unwrap();
        assert_eq!(record, key, "{what:?}");
        assert_eq!(demand(&w), demand(&none), "{what:?}: {first}");
        assert_eq!(demand(&w).0, 0, "{what:?}: {first}");
        let second = w.poll().out;
        assert_eq!(told(&world), 1, "{what:?}: {second}");
        std::fs::remove_file(w.limit_file()).unwrap();
        let open = w.poll().out;
        assert_eq!(told(&world), 1, "{what:?}: {open}");
        assert_eq!(w.started(), "", "{what:?}: {open}");
    }
}

#[test]
fn a_good_approval_comment_is_counted_with_no_room_and_not_answered() {
    let world = with(Comment::Good);
    let (w, _served) = shut(&world);
    let out = w.poll().out;
    assert_eq!(demand(&w).0, 1, "{out}");
    assert_eq!(told(&world), 0, "{out}");
    assert_eq!(w.started(), "", "{out}");
    std::fs::remove_file(w.limit_file()).unwrap();
    let out = w.poll().out;
    assert_eq!(w.started(), "7 ", "{out}");
}

/// Paused and drained polls answer nothing; the answer comes once they end.
#[test]
fn a_paused_or_drained_factory_answers_no_approval_comment() {
    for paused in [true, false] {
        let world = with(Comment::Stranger);
        let (w, _served) = shut(&world);
        let flag = Home::new(&w.home).state(Kept::Pause);
        if paused {
            w.pause_flag(r#"{"by": "boss", "at": "2026-10-15T10:00:00Z", "reason": "weekend"}"#);
        } else {
            w.limit(0, false, "", "draining");
        }
        let out = w.poll().out;
        assert_eq!(told(&world), 0, "{paused}: {out}");
        if paused {
            std::fs::remove_file(flag).unwrap();
        } else {
            w.limit(0, true, "", "industry: nothing waiting");
        }
        let out = w.poll().out;
        assert_eq!(told(&world), 1, "{paused}: {out}");
    }
}

/// Issue 7 is a part of epic 5, which alice approved, too: its refused comment
/// is answered once whether or not a comment of hers holds the epic since, with
/// no room and with room. With room the epic's approval starts the part, and
/// its hold keeps it and is said beside the answer.
#[test]
fn a_refused_comment_on_a_part_is_answered_once_beside_a_hold_on_its_epic() {
    let kind = |held: bool, what: Comment| {
        let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
        if held {
            said_by(&world, 5, credited(&world, "alice"), 400, &[HOLD]);
        }
        commented_as(world, what)
    };
    let managed = |world: &Fake, room: bool| {
        let (w, served) = host_of(world, &[From::Epic, From::Comment]);
        manage(&w);
        if !room {
            w.limit(0, true, "", "industry: nothing waiting");
        }
        (w, served)
    };
    let holds = "a comment by alice holds its epic #5 since";
    for held in [true, false] {
        for what in [Comment::Edited, Comment::Used, Comment::Stranger] {
            for room in [false, true] {
                let case = format!("{held} {what:?} {room}");
                let world = kind(held, what);
                let (w, _served) = managed(&world, room);
                let out = w.poll().out;
                assert_eq!(told(&world), 1, "{case}: {out}");
                if !room {
                    let (none, _served) = managed(&kind(held, Comment::None), false);
                    none.poll();
                    assert_eq!(w.started(), "", "{case}: {out}");
                    assert_eq!(demand(&w).0, demand(&none).0, "{case}: {out}");
                    std::fs::remove_file(w.limit_file()).unwrap();
                }
                let out = if room { out } else { w.poll().out };
                assert_eq!(told(&world), 1, "{case}: {out}");
                assert_eq!(w.started(), if held { "" } else { "7 " }, "{case}: {out}");
                assert_eq!(out.contains(holds), held, "{case}: {out}");
            }
        }
    }
}

/// `world` with issue 8, in planning since alice asked for it.
fn planned(world: Fake) -> Fake {
    let now = tehas_core::time::now();
    let plan = plan_mark(&world);
    let on = credited_mark(&world, plan.clone(), "alice", now - 520, PLAN_PIN);
    let mut off = credited_mark(&world, plan.clone(), FACTORY, now - 499, PLAN_PIN);
    off.what = Happened::Unmarked(plan.clone());
    let world = world.ticket(8, |t| {
        let t = t.title("Eight").text("More words.");
        t.mark(Mark::State(State::Planning)).seeded(on).seeded(off)
    });
    // The repository has the label.
    world.ticket(9, |t| {
        t.mark(plan).closed(tehas_ports::CloseReason::NotPlanned)
    })
}

/// A planning turn of issue 8 was put off and waits for a later poll, as one
/// does that found the upstream busy. The refused comment on issue 7 is
/// answered once beside it, whether the turn waits on or runs now, which ends
/// that poll and leaves the answer to the next one.
#[test]
fn a_refused_comment_is_answered_once_beside_a_planning_turn_that_was_put_off() {
    for goes in [true, false] {
        for what in [Comment::Edited, Comment::Used, Comment::Stranger] {
            let world = planned(with(what));
            let (w, _served) = shut(&world);
            pins_saved(&w, &[(READY, READY_PIN), (PLAN_MARK, PLAN_PIN)]);
            let brief = w.home.join("brief.md");
            std::fs::write(&brief, "Eight\n").unwrap();
            let mut begin = vec!["plan-begin", "8", "--by", "alice", "--label", PLAN_MARK];
            begin.extend(["--brief-file", brief.to_str().unwrap()]);
            let r = w.store_at(tehas_core::time::now() - 500, &begin);
            assert_eq!(r.rc, 0, "{}", r.out);
            let left = Home::new(&w.home).plan_file(8, ".refused");
            let words = ["fake-plan", "8", "--session", "abc-123"];
            std::fs::write(&left, words.map(|a| format!("{a}\0")).concat()).unwrap();
            if !goes {
                w.limit(0, false, "2099-01-01T00:00:00Z", "industry: no planning");
            }
            let case = format!("{goes} {what:?}");
            for poll in 1..=3 {
                let out = w.poll().out;
                let ended = goes && poll == 1;
                assert_eq!(told(&world), usize::from(!ended), "{case} {poll}: {out}");
                assert_eq!(w.started(), "", "{case} {poll}: {out}");
                assert_eq!(w.plan_calls().contains('8'), goes, "{case} {poll}: {out}");
                if !goes {
                    has(&out, "planning #8 waits: its own turn has not run yet");
                }
            }
        }
    }
}
