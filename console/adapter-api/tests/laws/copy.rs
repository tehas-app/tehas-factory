//! What the host copies of an adapter's answer. An answer's strings and
//! lists may all point at the same bytes of the adapter's memory, so the
//! host that copied every item whole could copy many times the memory the
//! adapter may have. The shim holds each answer to a budget of bytes as it
//! is read: past it the answer is `Unread(Cut)`.

use tehas_ports::fake::{FakeSite, World};
use tehas_ports::*;

use crate::probe::{self, Lie, ALIASED, MEMORY};

const C: Caller = Caller::new("test.adapter");

/// The shim's budget of one answer (`ANSWER` in src/shim.rs).
const BUDGET: usize = 64 << 20;

fn b(n: u32) -> Bound {
    Bound::new(n).unwrap()
}

/// `read`'s answer, and the most bytes this thread held more than before
/// while it ran.
fn measured<R>(read: impl FnOnce() -> R) -> (R, usize) {
    let (before, _) = crate::held_and_most();
    let answer = read();
    let (_, most) = crate::held_and_most();
    (answer, most.saturating_sub(before))
}

#[test]
fn an_aliased_answer_is_cut_before_the_host_copies_past_its_budget() {
    let w = World::new();
    let adapter = probe::aliased(FakeSite::new(&w));
    let mut h = adapter.code_host(&Actor::Ours(Scope::Full), C).unwrap();
    let tags: u32 = 4096;
    let whole = tags as usize * ALIASED as usize;
    // Copied item by item, the answer is a thousand times the memory the
    // adapter may have, and far past the budget.
    assert!(whole > 1000 * MEMORY);
    assert!(whole > 60 * BUDGET);
    let (answer, copied) = measured(|| h.tags(b(tags)).map(|t| t.into_items().len()));
    eprintln!("the host held at most {copied} bytes more while it read {whole} bytes of tags");
    assert_eq!(answer, Err(Outcome::Unread(Unread::Cut)));
    assert!(
        copied <= BUDGET,
        "{copied} bytes copied, the budget is {BUDGET}"
    );
    // The cut leaves the instance, as a trap does: it answers no more.
    assert_eq!(
        h.facts().map(|_| ()),
        Err(Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe,
        })
    );
}

#[test]
fn an_aliased_answer_within_the_budget_is_read_whole() {
    let w = World::new();
    let adapter = probe::aliased(FakeSite::new(&w));
    let mut h = adapter.code_host(&Actor::Ours(Scope::Full), C).unwrap();
    let tags = h.tags(b(8)).unwrap().into_items();
    assert_eq!(tags.len(), 8);
    for tag in tags {
        assert_eq!(tag.name.as_str().len(), ALIASED as usize);
        assert_eq!(tag.commit.as_str(), "a".repeat(40));
    }
}

#[test]
fn an_adapter_is_made_under_its_stores_memory_limit() {
    let w = World::new();
    let made = |memory| {
        probe::made(
            FakeSite::new(&w),
            Lie::None,
            Default::default(),
            memory,
            false,
        )
        .map(|_| ())
    };
    // The probe's memory is one page of 64 KiB, and it grows it to answer.
    assert!(made(MEMORY).is_ok());
    assert!(made(1 << 10).is_err());
}
