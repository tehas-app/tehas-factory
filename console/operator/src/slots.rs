//! The cap on runs at once. A run takes a slot or is refused; the slot is
//! freed when the run ends, by a trap or a panic as well, and its host
//! calls abandoned at their deadline have ended.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Debug)]
pub(crate) struct Slots {
    cap: usize,
    taken: Arc<AtomicUsize>,
}

/// A taken slot, freed on drop.
#[derive(Debug)]
pub(crate) struct Slot(Arc<AtomicUsize>);

impl Slots {
    pub(crate) fn new(cap: usize) -> Slots {
        Slots {
            cap,
            taken: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub(crate) fn take(&self) -> Option<Slot> {
        self.taken
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < self.cap).then_some(n + 1)
            })
            .ok()
            .map(|_| Slot(self.taken.clone()))
    }

    /// The slots taken now, for the laws of the cap: the cap itself
    /// gives and frees places through [`take`](Self::take) and the drop
    /// of a [`Slot`], and reads no number.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn taken(&self) -> usize {
        self.taken.load(Ordering::Acquire)
    }
}

impl Drop for Slot {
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
