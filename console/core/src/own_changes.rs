//! The factory's own changes, asked for in parts. The poll, `tehas-cycle
//! finish` and a cycle's report each ask for them, and all ask here: first
//! the list, of which the caller says which are its own, then those by
//! number.

use std::collections::{BTreeSet, VecDeque};
use tehas_ports::{
    Bound, ChangeDigest, ChangeFilter, ChangeNo, ChangeState, ChangeStates, Got, Outcome, Unread,
    Whole,
};

/// The most changes one question names.
const NAMED_MAX: usize = 10;
/// The most questions one read asks beside one for each `NAMED_MAX`, where
/// an answer is cut and its numbers are asked in halves.
const HALVES_MAX: usize = 40;

/// A read of the factory's own changes that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub why: Outcome,
    /// The change that could not be read, None where the failure is the
    /// list's or a whole question's.
    pub no: Option<ChangeNo>,
}

impl Failed {
    /// The reason, with the change it is of.
    pub fn line(&self) -> String {
        match self.no {
            Some(no) => format!("#{}: {}", no.get(), self.why.line()),
            None => self.why.line().to_string(),
        }
    }
}

impl From<Outcome> for Failed {
    fn from(why: Outcome) -> Failed {
        Failed { why, no: None }
    }
}

/// The changes `filter` takes that are `own`, each with its body, in the
/// order of the list. `ask` puts one question to the code host, with the
/// caller's own tries.
///
/// Every number asked for is answered once, by its own change and with its
/// body, or the answer is `Unread(Inconsistent)`: a change without its body
/// is never taken for one that names nothing. One that left the filter's
/// states between the two reads is left out. Where an answer is cut each
/// half of its numbers is asked, down to one, which `Failed` then names.
pub fn in_parts(
    filter: &ChangeFilter,
    bound: Bound,
    own: impl Fn(&ChangeDigest) -> bool,
    mut ask: impl FnMut(&ChangeFilter, Bound) -> Got<Whole<ChangeDigest>>,
) -> Result<Vec<ChangeDigest>, Failed> {
    let plain = ChangeFilter {
        bodies: false,
        ..filter.clone()
    };
    let list = ask(&plain, bound)?.into_items();
    // A list read in pages may give a change twice.
    let mut seen = BTreeSet::new();
    let numbers: Vec<ChangeNo> = list
        .iter()
        .filter(|c| own(c))
        .map(|c| c.no)
        .filter(|n| seen.insert(n.get()))
        .collect();
    let mut out = Vec::new();
    let mut halves = 0;
    let mut left: VecDeque<&[ChangeNo]> = numbers.chunks(NAMED_MAX).collect();
    while let Some(asked) = left.pop_front() {
        let named = ChangeFilter {
            states: ChangeStates::All,
            numbers: asked.to_vec(),
            bodies: true,
            ..Default::default()
        };
        let mut got = match ask(&named, bound) {
            Ok(whole) => whole.into_items(),
            Err(why @ Outcome::Unread(Unread::Cut | Unread::TooLarge)) => {
                if asked.len() == 1 || halves + 2 > HALVES_MAX {
                    let no = asked.first().copied();
                    return Err(Failed { why, no });
                }
                halves += 2;
                let (one, other) = asked.split_at(asked.len() / 2);
                left.push_front(other);
                left.push_front(one);
                continue;
            }
            Err(why) => return Err(why.into()),
        };
        if got.len() != asked.len() {
            return Err(Outcome::Unread(Unread::Inconsistent).into());
        }
        for no in asked {
            // As many answers as numbers, and one taken for each: none is
            // missing, given twice or of another number.
            let at = got.iter().position(|c| c.no == *no && c.body.is_some());
            let at = at.ok_or(Outcome::Unread(Unread::Inconsistent))?;
            out.push(got.swap_remove(at));
        }
    }
    out.retain(|c| within(filter.states, &c.state));
    Ok(out)
}

fn within(states: ChangeStates, state: &ChangeState) -> bool {
    match states {
        ChangeStates::All => true,
        ChangeStates::Open => matches!(state, ChangeState::Open),
        ChangeStates::Merged => matches!(state, ChangeState::Merged { .. }),
        ChangeStates::Closed => matches!(state, ChangeState::Closed { .. }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{Actor, At, Caller, CodeHost, Refusal, Scope, Site};

    const OPEN: ChangeFilter = ChangeFilter {
        states: ChangeStates::Open,
        author: None,
        head: None,
        carrying: Vec::new(),
        closing: Vec::new(),
        merged_since: None,
        updated_since: None,
        numbers: Vec::new(),
        bodies: true,
    };

    fn bound() -> Bound {
        Bound::new(100).unwrap()
    }

    fn host(w: &World) -> Box<dyn CodeHost + Send> {
        FakeSite::new(w)
            .code_host(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap()
    }

    /// `n` own changes from #1, and a fork's after them.
    fn world(n: u64) -> World {
        let w = (1..=n).fold(World::new(), |w, i| {
            w.change(i, &format!("work-{i}"), |c| c.body(&format!("Closes #{i}")))
        });
        w.change(99, "work-1", |c| c.fork(true).body("Closes #1"))
    }

    fn numbers(got: &[ChangeDigest]) -> Vec<u64> {
        got.iter().map(|c| c.no.get()).collect()
    }

    /// What `in_parts` gives of two own changes when the code host's
    /// second answer is `change`d.
    fn second(change: impl Fn(&mut Vec<ChangeDigest>)) -> Result<Vec<ChangeDigest>, Failed> {
        let w = world(2);
        let mut h = host(&w);
        in_parts(
            &OPEN,
            bound(),
            |c| !c.from_fork,
            |f, b| {
                let mut got = h.changes(f, b)?.into_items();
                if !f.numbers.is_empty() {
                    change(&mut got);
                }
                Ok(Whole::new(got))
            },
        )
    }

    #[test]
    fn the_list_is_asked_first_and_then_ten_numbers_a_time() {
        for (own, asked) in [(0, vec![]), (1, vec![1]), (10, vec![10]), (11, vec![10, 1])] {
            let w = world(own);
            let mut h = host(&w);
            let mut questions = Vec::new();
            let got = in_parts(
                &OPEN,
                bound(),
                |c| !c.from_fork,
                |f, b| {
                    assert_eq!(f.bodies, !f.numbers.is_empty());
                    questions.push(f.numbers.len());
                    h.changes(f, b)
                },
            )
            .unwrap();
            assert_eq!(numbers(&got), (1..=own).collect::<Vec<_>>());
            for c in &got {
                assert_eq!(c.body, Some(format!("Closes #{}", c.no.get())));
            }
            assert_eq!(questions, [vec![0], asked].concat());
        }
    }

    /// A list on smaller pages says of no change whether it can merge and
    /// gives no size. Each own change comes with what its number answers.
    #[test]
    fn the_merge_state_and_the_size_are_of_the_answer_by_number() {
        use tehas_ports::{Mergeable, NotMergeable};
        let conflict = Mergeable::No(NotMergeable::Conflict);
        let w = world(1)
            .change(2, "work-2", |c| c.merge_state(conflict))
            .lean_lists();
        let mut h = host(&w);
        let plain = ChangeFilter {
            bodies: false,
            ..OPEN
        };
        for c in h.changes(&plain, bound()).unwrap().items() {
            assert_eq!((c.merge_state, c.size), (Mergeable::Unknown, None));
        }
        let got = in_parts(&OPEN, bound(), |c| !c.from_fork, |f, b| h.changes(f, b)).unwrap();
        let states: Vec<_> = got.iter().map(|c| c.merge_state).collect();
        assert_eq!(states, [Mergeable::Yes, conflict]);
        assert!(got.iter().all(|c| c.size.is_some()), "{got:?}");
    }

    /// A list the site cut is no list: nothing of it is asked by number and
    /// nothing of it is given.
    #[test]
    fn a_list_that_is_cut_is_never_taken_for_whole() {
        let mut asked = 0;
        let got = in_parts(
            &OPEN,
            bound(),
            |_| true,
            |_, _| {
                asked += 1;
                Err(Outcome::Unread(Unread::Cut))
            },
        );
        assert_eq!(got, Err(Outcome::Unread(Unread::Cut).into()));
        assert_eq!(asked, 1);
    }

    #[test]
    fn a_number_that_is_not_answered_is_unread() {
        let got = second(|all| {
            all.pop();
        });
        assert_eq!(got, Err(Outcome::Unread(Unread::Inconsistent).into()));
    }

    #[test]
    fn a_number_answered_twice_is_unread() {
        let twice = second(|all| all.push(all[0].clone()));
        assert_eq!(twice, Err(Outcome::Unread(Unread::Inconsistent).into()));
        let instead = second(|all| all[1] = all[0].clone());
        assert_eq!(instead, Err(Outcome::Unread(Unread::Inconsistent).into()));
    }

    #[test]
    fn a_number_answered_with_another_is_unread() {
        let other = |all: &mut Vec<ChangeDigest>| all[1].no = ChangeNo::new(7).unwrap();
        assert_eq!(
            second(other),
            Err(Outcome::Unread(Unread::Inconsistent).into())
        );
    }

    #[test]
    fn a_number_answered_without_its_body_is_unread() {
        let got = second(|all| all[1].body = None);
        assert_eq!(got, Err(Outcome::Unread(Unread::Inconsistent).into()));
    }

    #[test]
    fn a_change_closed_between_the_reads_is_left_out() {
        let at = At::new(1);
        let got = second(|all| all[0].state = ChangeState::Closed { at }).unwrap();
        assert_eq!(numbers(&got), [2]);
    }

    #[test]
    fn a_change_the_list_gives_twice_is_asked_once() {
        let w = world(2);
        let mut h = host(&w);
        let got = in_parts(
            &OPEN,
            bound(),
            |c| !c.from_fork,
            |f, b| {
                let mut got = h.changes(f, b)?.into_items();
                if f.numbers.is_empty() {
                    got.push(got[0].clone());
                }
                Ok(Whole::new(got))
            },
        );
        assert_eq!(numbers(&got.unwrap()), [1, 2]);
    }

    /// The questions of `own` changes where no more than `most` of them fit
    /// one answer, and what came of them.
    fn fitting(own: u64, most: usize) -> (Vec<usize>, Result<Vec<u64>, Failed>) {
        let w = world(own);
        let mut h = host(&w);
        let mut questions = Vec::new();
        let got = in_parts(
            &OPEN,
            bound(),
            |c| !c.from_fork,
            |f, b| {
                questions.push(f.numbers.len());
                match f.numbers.len() > most {
                    true => Err(Outcome::Unread(Unread::Cut)),
                    false => h.changes(f, b),
                }
            },
        );
        (questions, got.map(|all| numbers(&all)))
    }

    #[test]
    fn a_cut_answer_is_asked_in_halves_and_keeps_the_order() {
        let (questions, got) = fitting(10, 3);
        assert_eq!(questions, [0, 10, 5, 2, 3, 5, 2, 3]);
        assert_eq!(got, Ok((1..=10).collect()));
    }

    #[test]
    fn a_change_that_is_cut_alone_is_named() {
        let (questions, got) = fitting(10, 0);
        assert_eq!(questions, [0, 10, 5, 2, 1]);
        let failed = got.unwrap_err();
        assert_eq!(failed.no.map(ChangeNo::get), Some(1));
        assert_eq!(failed.why, Outcome::Unread(Unread::Cut));
        let line = failed.why.line();
        assert_eq!(failed.line(), format!("#1: {line}"));
    }

    #[test]
    fn the_questions_of_halves_have_a_bound() {
        let (questions, got) = fitting(60, 1);
        assert!(got.is_err());
        assert!(questions.len() <= 1 + 6 + HALVES_MAX, "{questions:?}");
    }

    #[test]
    fn a_failure_of_either_read_is_the_answer() {
        for at in [1, 2] {
            let w = world(1);
            let mut h = host(&w);
            let mut n = 0;
            let got = in_parts(
                &OPEN,
                bound(),
                |_| true,
                |f, b| {
                    n += 1;
                    match n == at {
                        true => Err(Outcome::Refused(Refusal::Unsupported)),
                        false => h.changes(f, b),
                    }
                },
            );
            assert_eq!(got, Err(Outcome::Refused(Refusal::Unsupported).into()));
        }
    }

    /// A digest that leaves out where its head is does not read, so no
    /// caller can take it for its own.
    #[test]
    fn a_change_that_leaves_out_a_field_does_not_read() {
        let w = world(1);
        let one = host(&w).changes(&OPEN, bound()).unwrap().into_items();
        let mut v = serde_json::to_value(&one[0]).unwrap();
        assert!(serde_json::from_value::<ChangeDigest>(v.clone()).is_ok());
        assert!(v.as_object_mut().unwrap().remove("from_fork").is_some());
        assert!(serde_json::from_value::<ChangeDigest>(v).is_err());
    }
}
