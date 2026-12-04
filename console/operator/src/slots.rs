//! The cap on runs at once. A run takes a slot or is refused; the slot is
//! freed when the run ends, by a trap or a panic as well.

use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug)]
pub(crate) struct Slots {
    cap: usize,
    taken: AtomicUsize,
}

/// A taken slot, freed on drop.
pub(crate) struct Slot<'a>(&'a AtomicUsize);

impl Slots {
    pub(crate) fn new(cap: usize) -> Slots {
        Slots {
            cap,
            taken: AtomicUsize::new(0),
        }
    }

    pub(crate) fn take(&self) -> Option<Slot<'_>> {
        self.taken
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < self.cap).then_some(n + 1)
            })
            .ok()
            .map(|_| Slot(&self.taken))
    }

    pub(crate) fn taken(&self) -> usize {
        self.taken.load(Ordering::Acquire)
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_up_to_the_cap_and_back() {
        let slots = Slots::new(2);
        let a = slots.take().expect("one");
        let b = slots.take().expect("two");
        assert!(slots.take().is_none());
        assert_eq!(slots.taken(), 2);
        drop(a);
        assert_eq!(slots.taken(), 1);
        let c = slots.take().expect("a freed slot");
        drop((b, c));
        assert_eq!(slots.taken(), 0);
    }
}
