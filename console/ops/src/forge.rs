//! The bound of one call of gh, and the runnable check, for the two modules
//! that still take them from here.

use std::time::Duration;

/// The bound of one call of gh: the thirty seconds the dispatcher's reads give
/// it, so the two readers of one issue wait the same time for an answer. The
/// same number is in `console/dispatch/src/read/run.rs`; both are 30 and
/// neither reads the other's.
pub const CALL_BOUND: Duration = Duration::from_secs(30);

pub use tehas_core::file::runnable;
