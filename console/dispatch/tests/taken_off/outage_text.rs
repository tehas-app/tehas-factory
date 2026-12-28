//! What a retry after a provider outage rests on: the text a person approved,
//! whoever changed it since.

use super::ids::{author, Id};
use super::ids_edit::{edited, renamed};
use super::*;

/// Issue 7 parked by an outage, `change` done to it after its approval.
fn after(
    from: From,
    change: impl FnOnce(&Fake),
) -> (World, tehas_adapter_api::serve::Served, Fake) {
    parked_in(from, (READY, None), &[], OUTAGE, &[], 0, |w| {
        change(&w);
        w
    })
}

const TOLD: &str = "its title or text was changed after it was first approved";

/// Another text than the approved one starts nothing, and the issue says so
/// once. A person's `tehas:ready` starts it then.
#[test]
fn a_retry_after_an_outage_waits_for_a_person_once_the_text_is_another() {
    for from in [From::Epic, From::Comment] {
        for who in ["alice", "mallory"] {
            for ago in [550, 300] {
                let case = format!("{from:?} {who} {ago}");
                let (w, _served, world) = after(from, |w| {
                    edited(
                        w,
                        author(w, who, Id::Recorded),
                        ago,
                        &with_spec("Other words."),
                    );
                });
                let out = w.poll().out + &w.poll().out;
                assert_eq!(w.started(), "", "{case}: {out}");
                assert_eq!(spent(&w), 1, "{case}: {out}");
                let line = "skip #7: its retry after a provider outage is not started";
                assert_eq!(out.matches(line).count(), 1, "{case}: {out}");
                let said = said_of(&world, 7);
                let told: Vec<_> = said.iter().filter(|s| s.contains(TOLD)).collect();
                assert_eq!(told.len(), 1, "{case}: {said:?}");
                let ready = tehas_core::credit::GrantLabel::Ready.name();
                has(told[0], &format!("applies `{ready}`"));
                let ready = Mark::Act(Act::Approve);
                let now = tehas_core::time::now();
                let on = credited_mark(&world, ready.clone(), "alice", now - 20, READY_PIN);
                let _ = world.clone().ticket(7, |t| t.mark(ready).seeded(on));
                let out = w.poll().out;
                assert_eq!(w.started(), "7 ", "{case}: {out}");
            }
        }
    }
}

/// The approved words start by themselves: never changed, changed and put
/// back, and under a new title of a listed person's.
#[test]
fn a_retry_after_an_outage_starts_by_itself_on_the_approved_text() {
    type Change = fn(&Fake);
    let changes: [(&str, Change); 3] = [
        ("none", |_| {}),
        ("put back", |w| {
            edited(
                w,
                author(w, "alice", Id::Recorded),
                400,
                &with_spec("Other words."),
            );
            edited(w, author(w, "alice", Id::Recorded), 300, WORDS);
        }),
        ("title", |w| {
            renamed(w, author(w, "alice", Id::Recorded), 300)
        }),
    ];
    for from in [From::Epic, From::Comment] {
        for (case, change) in changes {
            let (w, _served, world) = after(from, change);
            let out = w.poll().out;
            assert_eq!(w.started(), "7 ", "{from:?} {case}: {out}");
            let said = said_of(&world, 7);
            assert!(!said.iter().any(|s| s.contains(TOLD)), "{case}: {said:?}");
        }
    }
}

/// An issue that is owed the start again after an outage and has an open
/// session that is not one of `tehas:plan`: the end of the session, in a poll
/// without room for a cycle or with it, starts nothing then or later, and the
/// comment says that the cycle does not go on.
#[test]
fn a_retry_after_an_outage_is_spent_by_the_end_of_an_open_session() {
    use tehas_ports::{Actor, Caller, Scope, Site as _};
    for from in [From::Epic, From::Comment] {
        for full in [true, false] {
            let case = format!("{from:?}, {full}");
            let (w, _served, world) = after(from, |_| {});
            tehas_ports::fake::FakeSite::new(&world)
                .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
                .unwrap()
                .unmark(&world.key(7), &Mark::State(State::NeedsPerson))
                .unwrap();
            w.t_plan(
                7,
                serde_json::json!({"turns": 1, "options": ["A"], "comment": 4002,
                    "label": "tehas:refine"}),
            );
            assert_eq!(spent(&w), 0, "{case}");
            for poll in 1..=3 {
                let room = u32::from(!full || poll > 1);
                w.limit(room.into(), true, "", "no room now");
                let r = w.poll();
                assert_eq!(w.started(), "", "{case}, poll {poll}: {}", r.out);
                // A poll with room for a cycle spends it as well.
                assert!(spent(&w) >= 1, "{case}, poll {poll}: {}", r.out);
            }
            let said = said_of(&world, 7).concat();
            let told = said.matches("that cycle does not go on by itself");
            assert_eq!(told.count(), 1, "{case}: {said}");
        }
    }
}

/// The retry is said on the issue with its start: at no poll while the start
/// waits, here for the answer to its running mark, and once when it goes.
#[test]
fn a_retry_after_an_outage_is_said_once_when_it_starts() {
    use std::sync::Arc;
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
    for from in [From::Epic, From::Comment] {
        let (w, _served, world) = after(from, |_| {});
        let lost = Fault::TimeoutMaybe { applied: false };
        let site = Faulty::new(FakeSite::new(&world));
        let site = site.on(Op::Tickets(TicketsOp::Mark), lost).times(3);
        let site = Arc::new(CleanIds::new(Arc::new(site)));
        let again = tehas_adapter_api::serve::Served::temp(site).unwrap();
        let (sock, dir) = again.env();
        w.env(sock, &dir.to_string_lossy());
        for poll in 0..5 {
            let out = w.poll().out;
            let gone = usize::from(poll > 2);
            assert_eq!(w.started(), "7 ".repeat(gone), "{from:?} {poll}: {out}");
            assert_eq!(spent(&w), gone as u64, "{from:?} {poll}: {out}");
            let said = said_of(&world, 7).concat();
            let told = said.matches("Tehas starts this issue again on its own");
            assert_eq!(told.count(), gone, "{from:?} {poll}: {out}");
        }
    }
}
