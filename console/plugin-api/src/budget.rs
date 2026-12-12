//! What a run has left of its budgets. The run's top `Host` and every
//! `run.module` child hold the same `Budget`, so a child spends only what
//! its parent left.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::grant::Grants;

/// The modules a run may load through `wasm.load` (part 1.1), its top
/// instance and its `run.module` children together. A loaded module is an
/// instance of the run's store until the run ends, so a dropped handle
/// gives no place back. Part 1.1 caps the modules' bytes, not their
/// number; the operator's limiter counts the same instances
/// (`tehas_operator`'s limits take this number), and this cap answers the
/// call with `budget` before the limiter would trap the run.
pub const MODULES: u32 = 16;

/// The tokens left of `model:<tokens>`, the issues of `files:<n>` read and
/// the modules loaded. A clone is the same pool.
#[derive(Clone, Debug)]
pub struct Budget(Arc<Mutex<Spent>>);

#[derive(Debug)]
pub(crate) struct Spent {
    pub(crate) tokens_left: u32,
    pub(crate) given: BTreeSet<u32>,
    /// The `n` of `files:<n>`: the most issues `given` may hold.
    pub(crate) given_max: u32,
    pub(crate) modules: u32,
}

impl Budget {
    /// A run's whole budgets, as its grants give them.
    pub fn new(grants: &Grants) -> Budget {
        Budget(Arc::new(Mutex::new(Spent {
            tokens_left: grants.tokens().unwrap_or(0),
            given: BTreeSet::new(),
            given_max: grants.given_issues().unwrap_or(0),
            modules: 0,
        })))
    }

    pub fn tokens_left(&self) -> u32 {
        self.spent().tokens_left
    }

    /// The end of a model call that took `reserved` tokens before it was
    /// asked (`crate::host::Host::chat_rules`): a call that answers in
    /// time gives back what it reserved and did not use, and what was
    /// used past the reservation is spent too, down to none left. A call
    /// that failed, or that the run stopped waiting for, keeps its
    /// reservation spent: the caller settles a failed call with all of it
    /// used, and never settles an abandoned one at all. An answer with no
    /// usage figures counts as the tokens asked.
    pub fn settle_tokens(&self, reserved: u32, used: u32) {
        let mut spent = self.spent();
        let back = reserved.saturating_sub(used);
        let over = used.saturating_sub(reserved);
        spent.tokens_left = spent.tokens_left.saturating_add(back).saturating_sub(over);
    }

    // A panic while the lock is held leaves the numbers whole.
    pub(crate) fn spent(&self) -> MutexGuard<'_, Spent> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
