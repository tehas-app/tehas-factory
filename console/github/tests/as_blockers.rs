//! `Board::as_blockers` as the adapter answers it: what each number names,
//! a ticket or a change, with its state, in one GraphQL question a slot a
//! number (Decided 122). Replayed from `tests/recorded/blockers/live/`, the
//! live answers of `tehas-app/tehas-rec-blockers` (kit run #1, 2026-11-26):
//! issue 1 open, issue 2 closed, pull request 3 open, 4 merged and 5
//! closed, and the same question with 1005, a number that never was. The
//! run asked each number under an alias of its own; the slot question is
//! answered from it with its aliases renamed (`slots`).
//! `tests/synthetic/blockers/` holds the faults GitHub cannot give.

mod answers;
mod slots;

use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};
use tehas_core::forge::{Failed, GhRunner};
use tehas_github::GitHub;
use tehas_ports::{
    laws, Blocker, BlockerState, Board, ChangeNo, Got, Item, Outcome, Passing, Ref, Sent,
    TicketKey, Unread, ALL_MAX,
};

use slots::field;

const PROJECT: &str = "tehas-app/tehas-rec-blockers";
const MALFORMED: Outcome = Outcome::Unread(Unread::Malformed);

/// The numbers each question asked, in the order asked.
type Asked = Arc<Mutex<Vec<Vec<u64>>>>;

/// The numbers kit run #1 asked of in its `calls.log` line 21, answered by
/// `as-blockers-found`.
const FOUND: [u64; 5] = [1, 2, 3, 4, 5];

/// The numbers kit run #1 asked of in its `calls.log` line 22, answered by
/// `as-blockers`.
const MISSING: [u64; 6] = [1, 2, 3, 4, 5, 1005];

/// The numbers a question asks, after the check that it is the blockers'
/// document of the corpus.
fn numbers_of(args: &[&str]) -> Vec<u64> {
    let query = field(args, "query").expect("a query");
    assert_eq!(query, slots::document("ItemsWithState"));
    slots::asked(args)
}

/// A runner that answers the blockers' question from the answers of one
/// state, when it asks the numbers the run asked:
/// `as-blockers-found` for `FOUND`, `as-blockers` for `MISSING`. `.json`
/// is gh's answer, `.fail` the reason it failed and `.answer.json` beside
/// it what gh printed as it failed, each with its aliases renamed to the
/// slots.
struct Replay {
    state: &'static str,
    asked: Asked,
}

impl GhRunner for Replay {
    fn run(&mut self, _: &[&str]) -> Result<String, String> {
        panic!("the blockers' question is asked with its answer kept")
    }

    fn run_answer(&mut self, args: &[&str]) -> Result<String, Failed> {
        assert_eq!(&args[..2], ["api", "graphql"]);
        assert_eq!(field(args, "owner"), Some("tehas-app"));
        assert_eq!(field(args, "name"), Some("tehas-rec-blockers"));
        let numbers = numbers_of(args);
        self.asked.lock().unwrap().push(numbers.clone());
        let name = match numbers.as_slice() {
            n if n == FOUND => "as-blockers-found",
            n if n == MISSING => "as-blockers",
            other => panic!("no recording of the question of {other:?}"),
        };
        let read = |ext: &str| {
            std::fs::read_to_string(answers::at(
                "blockers",
                self.state,
                &format!("{name}.{ext}"),
            ))
            .ok()
            .map(|out| slots::reslot(&out, &numbers, |n| format!("n{n}")))
        };
        if let Some(out) = read("json") {
            return Ok(out);
        }
        match std::fs::read_to_string(answers::at("blockers", self.state, &format!("{name}.fail")))
        {
            Ok(why) => Err(Failed {
                why: why.trim_end().to_string(),
                answer: read("answer.json"),
            }),
            Err(_) => panic!("no recording of {name} in {}", self.state),
        }
    }
}

fn adapter(state: &'static str) -> (GitHub, Asked) {
    let asked = Asked::default();
    let replay = Replay {
        state,
        asked: Arc::clone(&asked),
    };
    (GitHub::new(PROJECT, Box::new(replay)), asked)
}

/// A runner whose every question fails with `failed`, its questions kept.
struct Failing {
    failed: fn() -> Failed,
    asked: Asked,
}

impl GhRunner for Failing {
    fn run(&mut self, _: &[&str]) -> Result<String, String> {
        panic!("the blockers' question is asked with its answer kept")
    }

    fn run_answer(&mut self, args: &[&str]) -> Result<String, Failed> {
        self.asked.lock().unwrap().push(numbers_of(args));
        Err((self.failed)())
    }
}

fn failing(failed: fn() -> Failed) -> (GitHub, Asked) {
    let asked = Asked::default();
    let runner = Failing {
        failed,
        asked: Arc::clone(&asked),
    };
    (GitHub::new(PROJECT, Box::new(runner)), asked)
}

fn timed_out() -> Failed {
    Failed {
        why: "gh ran out of its 30s bound".to_string(),
        answer: None,
    }
}

fn no(n: u64) -> NonZeroU64 {
    NonZeroU64::new(n).unwrap()
}

fn ticket(n: u64, state: BlockerState) -> Got<Blocker> {
    Ok(Blocker::new(
        Ref::Here(Item::Ticket(TicketKey::Number(no(n)))),
        state,
    ))
}

fn change(n: u64, state: BlockerState) -> Got<Blocker> {
    Ok(Blocker::new(
        Ref::Here(Item::Change(ChangeNo::from(no(n)))),
        state,
    ))
}

#[test]
fn the_law_holds_on_the_adapter_in_one_question() {
    let (mut gh, asked) = adapter("live");
    let want = [
        (no(2), ticket(2, BlockerState::Closed)),
        (no(3), change(3, BlockerState::Open)),
        (no(1), ticket(1, BlockerState::Open)),
        (no(4), change(4, BlockerState::Merged)),
        (no(1005), Err(Outcome::NotFound)),
        (no(5), change(5, BlockerState::Closed)),
        (no(1), ticket(1, BlockerState::Open)),
    ];
    assert_eq!(
        laws::board::as_blockers_name_each_number(&mut gh, &want),
        Ok(())
    );
    assert_eq!(asked.lock().unwrap().len(), 1);
}

#[test]
fn the_law_holds_on_the_adapter_when_every_number_is_there() {
    let (mut gh, asked) = adapter("live");
    let want = [
        (no(5), change(5, BlockerState::Closed)),
        (no(4), change(4, BlockerState::Merged)),
        (no(3), change(3, BlockerState::Open)),
        (no(2), ticket(2, BlockerState::Closed)),
        (no(1), ticket(1, BlockerState::Open)),
    ];
    assert_eq!(
        laws::board::as_blockers_name_each_number(&mut gh, &want),
        Ok(())
    );
    assert_eq!(asked.lock().unwrap().len(), 1);
}

#[test]
fn the_adapter_asks_the_question_the_run_recorded() {
    let (mut gh, asked) = adapter("live");
    gh.as_blockers(&[no(1), no(2), no(3), no(4), no(5)]);
    gh.as_blockers(&[no(1005), no(5), no(4), no(3), no(2), no(1)]);
    assert_eq!(*asked.lock().unwrap(), [FOUND.to_vec(), MISSING.to_vec()]);
}

#[test]
fn no_number_asks_nothing() {
    let (mut gh, asked) = adapter("live");
    assert!(gh.as_blockers(&[]).is_empty());
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn ten_numbers_go_in_a_question_and_past_the_most_none_is_asked() {
    let (mut gh, asked) = failing(timed_out);
    let numbers: Vec<NonZeroU64> = (1..=25).rev().map(no).collect();
    assert_eq!(gh.as_blockers(&numbers).len(), 25);
    let chunks = asked.lock().unwrap().clone();
    assert_eq!(
        chunks,
        [
            (1..=10).collect::<Vec<u64>>(),
            (11..=20).collect(),
            (21..=25).collect()
        ]
    );
    // Eleven numbers are two questions.
    let (mut gh, asked) = failing(timed_out);
    let numbers: Vec<NonZeroU64> = (1..=11).map(no).collect();
    gh.as_blockers(&numbers);
    assert_eq!(asked.lock().unwrap().len(), 2);

    let (mut gh, asked) = failing(timed_out);
    let numbers: Vec<NonZeroU64> = (1..=u64::from(ALL_MAX.get()) + 1).map(no).collect();
    let got = gh.as_blockers(&numbers);
    assert!(got
        .iter()
        .all(|(_, a)| *a == Err(Outcome::Unread(Unread::Cut))));
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn a_state_not_of_its_kind_is_malformed_and_spoils_only_itself() {
    let (mut gh, _) = adapter("malformed");
    assert_eq!(
        gh.as_blockers(&[no(1), no(2), no(3), no(4), no(5)]),
        [
            (no(1), Err(MALFORMED)),
            (no(2), ticket(2, BlockerState::Closed)),
            (no(3), Err(MALFORMED)),
            (no(4), change(4, BlockerState::Merged)),
            (no(5), Err(MALFORMED)),
        ]
    );
}

#[test]
fn a_failed_question_is_its_outcome_for_every_number() {
    let (mut gh, asked) = failing(timed_out);
    let timeout = Outcome::Unavailable {
        why: Passing::Timeout,
        sent: Sent::Maybe,
    };
    assert_eq!(
        gh.as_blockers(&[no(1), no(2)]),
        [(no(1), Err(timeout.clone())), (no(2), Err(timeout))]
    );
    assert_eq!(asked.lock().unwrap().len(), 1);
}
