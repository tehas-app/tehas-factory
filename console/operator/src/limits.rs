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

/// What one run may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of every memory and table of the run together.
    pub memory: usize,
    pub time: Duration,
    pub fuel: u64,
}

impl Limits {
    /// The defaults for a run of the manifest's `timeout`.
    pub fn for_timeout(timeout: Duration) -> Limits {
        let time = timeout.min(MAX_TIME);
        Limits {
            memory: MEMORY,
            time,
            fuel: FUEL_PER_SECOND.saturating_mul(time.as_secs().max(1)),
        }
    }
}

/// The limit a trapped run passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Memory,
    Time,
    Fuel,
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Cause::Memory => "memory",
            Cause::Time => "time",
            Cause::Fuel => "fuel",
        })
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

/// Counts the bytes of every memory and table of one run against its cap.
/// A growth past it traps the run, rather than answering -1 to code that
/// may not check.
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
