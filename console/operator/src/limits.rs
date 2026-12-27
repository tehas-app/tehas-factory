//! A run's limits (part 1.4) and the memory limiter that holds the first.

use std::fmt;
use std::time::Duration;

use wasmtime::ResourceLimiter;

/// Memory cap per run: every linear memory and table of the run counts.
pub const MEMORY: usize = 128 << 20;

/// Time per run: the manifest's `timeout`, at most this.
pub const MAX_TIME: Duration = Duration::from_secs(600);

/// Fuel for each second of a run's time. Fuel is a backstop: well above
/// what compiled code spends in a second, so the time traps first and fuel
/// only stops a run whose epoch did not.
const FUEL_PER_SECOND: u64 = 10_000_000_000;

/// The bytes a table element is counted as: a pointer on a 64-bit host.
const TABLE_ELEMENT: usize = 8;

/// Host calls per run (part 1.4, H3): 10,000. The call past the cap
/// answers `budget` before it runs (`Run::call`), which fails the call,
/// not the run. The number leaves this module only inside a `Limits`.
const MAX_HOST_CALLS: u32 = 10_000;

// The counts of a run's core instances, memories and tables. Part 1.4 has
// no number for them, so they are the smallest the plugins need. They
// matter because every memory reserves about 4 GiB of address space
// however small it is, and costs nothing against the byte cap: with
// wasmtime's default of 10,000 a run could take the address space every
// other run needs. At these counts a run reserves about 75 GiB, and RUNS
// runs well under 1% of a 64-bit host's user address space.
//
// The engine component (part 1, componentize-js's StarlingMonkey after
// WASI-Virt), measured by instantiating it under ever smaller counts,
// needs 9 instances, 2 memories and 4 tables.
const ENGINE_INSTANCES: usize = 9;
const ENGINE_MEMORIES: usize = 2;
const ENGINE_TABLES: usize = 4;
/// The modules a run may load through `wasm.load` (part 1.1): each is an
/// instance of its own with a memory and a table. Part 1.1 caps their
/// bytes, not their number; the host's own count answers the call that
/// would pass it, so the limiter and the call hold one number.
const MODULES: usize = tehas_plugin_api::budget::MODULES as usize;
/// Core instances per run.
pub(crate) const INSTANCES: usize = ENGINE_INSTANCES + MODULES;
/// Linear memories per run.
pub(crate) const MEMORIES: usize = ENGINE_MEMORIES + MODULES;
/// Tables per run.
pub(crate) const TABLES: usize = ENGINE_TABLES + MODULES;

/// What one run may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of every memory and table of the run together.
    pub memory: usize,
    pub time: Duration,
    pub fuel: u64,
    /// Host calls the run may make (part 1.4, H3): the `Run` refuses the
    /// past with `budget` before the port is asked anything.
    pub host_calls: u32,
}

impl Limits {
    /// The defaults for a run of the manifest's `timeout`.
    pub fn for_timeout(timeout: Duration) -> Limits {
        let time = timeout.min(MAX_TIME);
        Limits {
            memory: MEMORY,
            time,
            fuel: FUEL_PER_SECOND.saturating_mul(time.as_secs().max(1)),
            host_calls: MAX_HOST_CALLS,
        }
    }
}

/// The error a growth past the cap traps with.
#[derive(Debug)]
pub(crate) struct OverMemory;

impl fmt::Display for OverMemory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the run's memory cap")
    }
}

impl std::error::Error for OverMemory {}

/// Whether `e` is wasmtime's refusal of an instance, memory or table past
/// the limiter's counts. It has no type of its own, so its words are
/// matched; the laws on the counts hold them.
pub(crate) fn over_count(e: &wasmtime::Error) -> bool {
    e.chain().any(|e| {
        let e = e.to_string();
        e.starts_with("resource limit exceeded: ") && e.contains(" count too high")
    })
}

/// Counts the bytes of every memory and table of one run against its cap.
/// A growth past it traps the run, rather than answering -1 to code that
/// may not check. It also caps the run's instances, memories and tables.
#[derive(Debug)]
pub(crate) struct Memory {
    cap: usize,
    used: usize,
    pub(crate) over: bool,
}

impl Memory {
    pub(crate) fn new(cap: usize) -> Memory {
        Memory {
            cap,
            used: 0,
            over: false,
        }
    }

    /// The bytes the cap still holds for a memory about to be created.
    pub(crate) fn left(&self) -> usize {
        self.cap.saturating_sub(self.used)
    }

    /// The bytes the limiter has counted: its own high-water mark, since
    /// a counted growth is never given back. The law of the engine's
    /// stepped clock reads it as a run's peak.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn used(&self) -> usize {
        self.used
    }

    /// `by` is `None` when the growth's bytes overflow.
    fn grow(&mut self, by: Option<usize>) -> wasmtime::Result<bool> {
        match by.and_then(|by| self.used.checked_add(by)) {
            Some(used) if used <= self.cap => {
                self.used = used;
                Ok(true)
            }
            _ => {
                self.over = true;
                Err(wasmtime::Error::new(OverMemory))
            }
        }
    }
}

impl ResourceLimiter for Memory {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        self.grow(Some(desired.saturating_sub(current)))
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        self.grow(desired.saturating_sub(current).checked_mul(TABLE_ELEMENT))
    }

    fn instances(&self) -> usize {
        INSTANCES
    }

    fn memories(&self) -> usize {
        MEMORIES
    }

    fn tables(&self) -> usize {
        TABLES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growth_counts_up_to_the_cap_and_no_further() {
        let mut m = Memory::new(100);
        assert!(m.memory_growing(0, 60, None).expect("fits"));
        assert!(m.memory_growing(60, 100, None).expect("fits exactly"));
        assert!(!m.over);
        assert!(m.memory_growing(100, 101, None).is_err());
        assert!(m.over);
    }

    #[test]
    fn a_table_element_counts_as_a_pointer() {
        let mut m = Memory::new(16);
        assert!(m.table_growing(0, 2, None).expect("16 bytes fit"));
        assert!(m.table_growing(2, 3, None).is_err());
        assert!(m.over);
    }

    #[test]
    fn a_growth_that_overflows_is_over() {
        let mut m = Memory::new(usize::MAX);
        assert!(m.memory_growing(0, usize::MAX, None).expect("fits"));
        assert!(m.table_growing(0, 1, None).is_err());
        let mut m = Memory::new(usize::MAX);
        assert!(m.table_growing(0, usize::MAX, None).is_err());
    }

    #[test]
    fn the_counts_hold_the_engine_and_its_modules() {
        let m = Memory::new(MEMORY);
        assert_eq!((m.instances(), m.memories(), m.tables()), (25, 18, 20));
    }

    #[test]
    fn only_a_count_past_the_limit_is_over_count() {
        let count = wasmtime::format_err!("resource limit exceeded: memory count too high at 19");
        assert!(over_count(&count));
        assert!(over_count(&count.context("instantiating")));
        assert!(!over_count(&wasmtime::format_err!(
            "resource limit exceeded"
        )));
        assert!(!over_count(&wasmtime::format_err!("memory count too high")));
    }

    /// The H3 numbers of part 1.4, pinned as the deadlines are. The
    /// read pool's own number is pinned beside it, in `budget.rs`.
    #[test]
    fn the_h3_defaults_are_part_1_4s() {
        assert_eq!(MAX_HOST_CALLS, 10_000);
        assert_eq!(
            Limits::for_timeout(Duration::ZERO).host_calls,
            MAX_HOST_CALLS
        );
    }

    #[test]
    fn fuel_is_at_least_a_seconds_worth() {
        assert_eq!(
            Limits::for_timeout(Duration::from_millis(10)).fuel,
            FUEL_PER_SECOND
        );
        assert_eq!(
            Limits::for_timeout(Duration::from_secs(3)).fuel,
            3 * FUEL_PER_SECOND
        );
        assert_eq!(
            Limits::for_timeout(Duration::from_secs(9000)).fuel,
            600 * FUEL_PER_SECOND
        );
    }
}
