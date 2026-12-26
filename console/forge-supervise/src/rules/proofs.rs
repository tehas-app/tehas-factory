//! The proofs K7 to K10 of the relay's rules. Each property is a function
//! of a few small inputs: under Kani a harness hands it every input of
//! its part of the domain, and the unit tests at the foot walk the same
//! domain, so a property that fails is seen in the gate's tests too.

use super::{
    ends_by, in_time, permitted, settle, Found, Op, Settle, Why, ANSWER_BY, LEAST, MAX_WRITES,
};

/// The four kinds of write, each a part of the domain of K7 and K8.
pub(crate) const OPS: [u8; 4] = [0, 1, 2, 3];

/// The write kind `k` names, on issue `no`.
pub(crate) fn op(k: u8, no: u64) -> Op {
    match k {
        0 => Op::Open,
        1 => Op::Edit(no),
        2 => Op::Comment(no),
        _ => Op::Other,
    }
}

/// What a search can find, each a part of the domain of K10.
pub(crate) const FOUND: [Found; 3] = [Found::Ours, Found::None, Found::Cannot];

/// K7: a write permitted was under the count, and the count it makes is
/// at most [`MAX_WRITES`].
pub(crate) fn k7(k: u8, run: usize, own: u64, no: u64, created: bool) {
    if permitted(run, op(k, no), own, created).is_ok() {
        assert!(run < MAX_WRITES);
        assert!(run.checked_add(1).is_some_and(|n| n <= MAX_WRITES));
    }
    if run >= MAX_WRITES {
        assert_eq!(permitted(run, op(k, no), own, created), Err(Why::Spent));
    }
}

/// K8: under the count, a comment is permitted iff its issue is the
/// cycle's own or one it created, an edit iff one it created, an open and
/// another port's write always.
pub(crate) fn k8(k: u8, run: usize, own: u64, no: u64, created: bool) {
    if run >= MAX_WRITES {
        return;
    }
    let got = permitted(run, op(k, no), own, created).is_ok();
    let want = match op(k, no) {
        Op::Comment(n) => n == own || created,
        Op::Edit(_) => created,
        Op::Open | Op::Other => true,
    };
    assert_eq!(got, want);
}

/// K9: a write's time ends at most [`ANSWER_BY`] after now, whatever the
/// arrival, and it is begun iff [`LEAST`] of it is left, with no
/// overflow at the ends of the clock.
pub(crate) fn k9_until(arrived: i64, now: i64) {
    let until = ends_by(arrived, now);
    assert!(until <= now.saturating_add(ANSWER_BY));
    if arrived <= now && arrived <= i64::MAX - ANSWER_BY {
        assert_eq!(until, arrived + ANSWER_BY);
    }
}

pub(crate) fn k9_left(until: i64, now: i64) {
    // The saturating difference decides as the exact one does, at the
    // ends of the clock too.
    let left = i128::from(until) - i128::from(now);
    assert_eq!(in_time(until, now), left >= i128::from(LEAST));
}

/// K10: a second open of a title whose first open is not settled writes
/// nothing: it answers the first's issue where the search found it, and
/// else it is held.
pub(crate) fn k10(f: usize) {
    let found = FOUND[f];
    let way = settle(found);
    assert_eq!(way == Settle::Answer, found == Found::Ours);
    assert_eq!(way == Settle::Held, found != Found::Ours);
}

#[cfg(kani)]
mod harnesses {
    use super::{FOUND, OPS};

    // K7 and K8 split by the kind of write, one harness each; the issue
    // numbers, the count and whether the issue was created are symbolic.
    // K10 is split by what the search found. The unit test
    // `the_splits_name_every_part_once_by_its_name` holds the two tables to
    // `OPS` and `FOUND`. K9 is two harnesses over the whole clock, each two
    // integers.

    macro_rules! by_op {
        ($($k7:ident $k8:ident = $i:literal;)*) => {
            $(
                #[kani::proof]
                fn $k7() {
                    super::k7(OPS[$i], kani::any(), kani::any(), kani::any(), kani::any());
                }

                #[kani::proof]
                fn $k8() {
                    super::k8(OPS[$i], kani::any(), kani::any(), kani::any(), kani::any());
                }
            )*
        };
    }

    by_op! {
        k7_open k8_open = 0;
        k7_edit k8_edit = 1;
        k7_comment k8_comment = 2;
        k7_other k8_other = 3;
    }

    macro_rules! by_found {
        ($($k10:ident = $i:literal;)*) => {
            $(
                #[kani::proof]
                fn $k10() {
                    super::k10($i);
                }
            )*
        };
    }

    by_found! {
        k10_ours = 0;
        k10_none = 1;
        k10_cannot = 2;
    }

    #[kani::proof]
    fn k9_until() {
        super::k9_until(kani::any(), kani::any());
    }

    #[kani::proof]
    fn k9_left() {
        super::k9_left(kani::any(), kani::any());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDGES: [i64; 9] = [
        i64::MIN,
        i64::MIN + 1,
        -110,
        -1,
        0,
        1,
        60,
        i64::MAX - 110,
        i64::MAX,
    ];

    /// The tables of `by_op!` and `by_found!` have a row for every part of
    /// their domain, once, and the names of a row say its part.
    #[test]
    fn the_splits_name_every_part_once_by_its_name() {
        use crate::proofs::rows;
        let source = include_str!("proofs.rs");
        let mut ops: Vec<String> = (0..OPS.len())
            .map(|i| {
                let kind = match op(OPS[i], 1) {
                    Op::Open => "open",
                    Op::Edit(_) => "edit",
                    Op::Comment(_) => "comment",
                    Op::Other => "other",
                };
                format!("k7_{kind} k8_{kind} = {i};")
            })
            .collect();
        ops.sort_unstable();
        assert_eq!(rows(source, "by_op"), ops);
        let mut found: Vec<String> = (0..FOUND.len())
            .map(|i| {
                let what = match FOUND[i] {
                    Found::Ours => "ours",
                    Found::None => "none",
                    Found::Cannot => "cannot",
                };
                format!("k10_{what} = {i};")
            })
            .collect();
        found.sort_unstable();
        assert_eq!(rows(source, "by_found"), found);
    }

    #[test]
    fn k7_and_k8_hold_on_every_kind_at_the_edges() {
        for k in OPS {
            for run in [0, 1, MAX_WRITES - 1, MAX_WRITES, MAX_WRITES + 1, usize::MAX] {
                for (own, no) in [(3, 3), (3, 4), (0, 0), (u64::MAX, u64::MAX), (3, u64::MAX)] {
                    for created in [false, true] {
                        k7(k, run, own, no, created);
                        k8(k, run, own, no, created);
                    }
                }
            }
        }
    }

    #[test]
    fn k9_holds_at_the_ends_of_the_clock() {
        for a in EDGES {
            for b in EDGES {
                k9_until(a, b);
                k9_left(a, b);
            }
        }
        let mut seed = crate::fuzz::Seeded::new(19);
        for _ in 0..10_000 {
            let (a, b) = (seed.u32(), seed.u32());
            let (a, b) = (i64::from(a) - (1 << 31), i64::from(b) - (1 << 31));
            k9_until(a, b);
            k9_left(a, b);
        }
    }

    #[test]
    fn k10_holds_on_every_answer() {
        for f in 0..FOUND.len() {
            k10(f);
        }
    }
}
