//! What a run has left of its budgets. The run's top `Host` and every
//! `run.module` child hold the same `Budget`, so a child spends only what
//! its parent left.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::grant::Grants;

/// The tokens left of `model:<tokens>` and the issues of `files:<n>` read.
/// A clone is the same pool.
#[derive(Clone, Debug)]
pub struct Budget(Arc<Mutex<Spent>>);

#[derive(Debug)]
pub(crate) struct Spent {
    pub(crate) tokens_left: u32,
    pub(crate) given: BTreeSet<u32>,
}

impl Budget {
    /// A run's whole budgets, as its grants give them.
    pub fn new(grants: &Grants) -> Budget {
        Budget(Arc::new(Mutex::new(Spent {
            tokens_left: grants.tokens().unwrap_or(0),
            given: BTreeSet::new(),
        })))
    }

    pub fn tokens_left(&self) -> u32 {
        self.spent().tokens_left
    }

    // A panic while the lock is held leaves the numbers whole.
    pub(crate) fn spent(&self) -> MutexGuard<'_, Spent> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
