//! What a run has left of its budgets. The run's top `Host` and every
//! `run.module` child hold the same `Budget`, so a child spends only what
//! its parent left. The read pool (part 1.4, H3) is the run's own too:
//! the `fs.*` and `git.*` ports of the operator charge it.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::bindings::tehas::plugin::types::Error;
use crate::grant::Grants;

/// The modules a run may load through `wasm.load` (part 1.1), its top
/// instance and its `run.module` children together. A loaded module is an
/// instance of the run's store until the run ends, so a dropped handle
/// gives no place back. Part 1.1 caps the modules' bytes, not their
/// number; the operator's limiter counts the same instances
/// (`tehas_operator`'s limits take this number), and this cap answers the
/// call with `budget` before the limiter would trap the run.
pub const MODULES: u32 = 16;

/// The bytes a run may read (part 1.4, H3): 256 MiB from one pool,
/// through `fs.*` and through `git.*`. A read past it answers `budget`,
/// which fails the call, not the run; a read that earns no bytes (an
/// empty file) spends nothing. The number leaves this module only as a
/// whole pool: [`Budget::new`] gives it.
const READ_MAX: usize = 256 << 20;

/// The tokens left of `model:<tokens>`, the issues of `files:<n>` read,
/// the modules loaded and the bytes read. A clone is the same pool.
#[derive(Clone, Debug)]
pub struct Budget {
    pool: Arc<Mutex<Spent>>,
    /// The pool's size, fixed when the run's budget is made.
    read_max: usize,
}

#[derive(Debug)]
pub(crate) struct Spent {
    pub(crate) tokens_left: u32,
    pub(crate) given: BTreeSet<u32>,
    /// The `n` of `files:<n>`: the most issues `given` may hold.
    pub(crate) given_max: u32,
    pub(crate) modules: u32,
    /// Bytes read through the read pool.
    pub(crate) read_bytes: usize,
}

impl Budget {
    /// A run's whole budgets, as its grants give them.
    pub fn new(grants: &Grants) -> Budget {
        Budget::make(grants, READ_MAX)
    }

    /// A budget whose read pool is `bytes` large: the maker the
    /// operator's laws use to stand at the edges of a small pool.
    #[cfg(any(feature = "testing", test))]
    pub fn with_read_cap(bytes: usize) -> Budget {
        Budget::make(&Grants::default(), bytes)
    }

    /// As [`new`](Self::new), with the read pool `bytes` large: the maker
    /// of the laws that stand at the edges of a small pool and spend the
    /// run's tokens too.
    #[cfg(any(feature = "testing", test))]
    pub fn with_read_cap_of(grants: &Grants, bytes: usize) -> Budget {
        Budget::make(grants, bytes)
    }

    fn make(grants: &Grants, bytes: usize) -> Budget {
        Budget {
            pool: Arc::new(Mutex::new(Spent {
                tokens_left: grants.tokens().unwrap_or(0),
                given: BTreeSet::new(),
                given_max: grants.given_issues().unwrap_or(0),
                modules: 0,
                read_bytes: 0,
            })),
            read_max: bytes,
        }
    }

    pub fn tokens_left(&self) -> u32 {
        self.spent().tokens_left
    }

    /// The end of a model call that held `reserved` tokens before it was
    /// asked, the tokens of its prompt and its ask together
    /// (`crate::host::Host::chat_rules`): the answer's usage, the prompt
    /// among it, replaces the hold, so a call that answers in time gives
    /// back what it reserved and did not use, and what was used past the
    /// reservation is spent too, down to none left. A call
    /// that failed, or that the run stopped waiting for, keeps its
    /// reservation spent: the caller settles a failed call with all of it
    /// used, and never settles an abandoned one at all. A call that never
    /// started is settled with none of it used, which gives the whole
    /// reservation back. An answer with no usage figures keeps its whole
    /// hold, the prompt's tokens beside the ask, and gives nothing back.
    /// A call past the run's host call cap is refused
    /// before its rules run, reserves nothing, and is never settled.
    pub fn settle_tokens(&self, reserved: u32, used: u32) {
        let mut spent = self.spent();
        let back = reserved.saturating_sub(used);
        let over = used.saturating_sub(reserved);
        spent.tokens_left = spent.tokens_left.saturating_add(back).saturating_sub(over);
    }

    /// The bytes the read pool still has.
    pub fn read_left(&self) -> usize {
        self.read_max.saturating_sub(self.spent().read_bytes)
    }

    /// Spend `bytes` of the read pool. Ok when the pool holds them; past
    /// it the pool is spent and the answer is `budget`, under the same
    /// lock, so two reads never both think they are the last one. The
    /// read pool is a run budget like tokens and modules: the pool's
    /// bytes are the budget, not a cap on one size.
    pub fn charge_read(&self, bytes: usize) -> Result<(), Error> {
        let mut spent = self.spent();
        match spent.read_bytes.checked_add(bytes) {
            Some(total) if total <= self.read_max => {
                spent.read_bytes = total;
                Ok(())
            }
            _ => {
                spent.read_bytes = self.read_max;
                Err(Error::Budget(format!(
                    "the run's read pool of {} bytes is spent",
                    self.read_max
                )))
            }
        }
    }

    /// Take one of the run's [`MODULES`] places for a `wasm.load`,
    /// checked and taken in one step under the budget's lock, before the
    /// load: loads that run at once, in the run and its `run.module`
    /// children, cannot pass the cap.
    pub fn reserve_module(&self) -> Result<(), Error> {
        let mut spent = self.spent();
        if spent.modules >= MODULES {
            return Err(Error::Budget(format!(
                "wasm.load: the run has loaded its {MODULES} modules"
            )));
        }
        spent.modules += 1;
        Ok(())
    }

    /// Give back a module place a load took and did not keep.
    pub fn give_module_back(&self) {
        let mut spent = self.spent();
        spent.modules = spent.modules.saturating_sub(1);
    }

    // A panic while the lock is held leaves the numbers whole.
    pub(crate) fn spent(&self) -> MutexGuard<'_, Spent> {
        self.pool.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pool's edges, held by the law of part 1.4 and the read
    /// budget: what is left reads whole, one byte past answers
    /// `budget`, an empty read spends nothing, and a spent pool stays
    /// spent.
    #[test]
    fn the_read_pool_keeps_to_the_cap_and_refuses_the_byte_past_it() {
        let pool = Budget::with_read_cap(4);
        assert_eq!(pool.read_left(), 4);
        pool.charge_read(3).expect("one byte under the cap");
        assert_eq!(pool.read_left(), 1);
        pool.charge_read(1).expect("to the cap");
        assert_eq!(pool.read_left(), 0);
        assert!(matches!(
            pool.charge_read(1),
            Err(Error::Budget(why))
                if why.contains("read pool") && why.contains("4 bytes")
        ));
        assert_eq!(pool.read_left(), 0, "a spent pool stayed spent");
        pool.charge_read(0)
            .expect("an empty read spends nothing, even spent");
        let pool = Budget::with_read_cap(4);
        pool.charge_read(5)
            .expect_err("a read of more than the pool");
        assert_eq!(
            pool.read_left(),
            0,
            "the failed read spent the pool at once"
        );
    }

    #[test]
    fn the_defaults_are_part_1_4s() {
        assert_eq!(READ_MAX, 256 << 20);
        assert_eq!(Budget::new(&Grants::default()).read_left(), READ_MAX);
    }
}
