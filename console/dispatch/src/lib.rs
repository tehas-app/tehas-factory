//! The dispatcher's decisions in Rust (#253). `decide` takes what a poll read
//! and returns what it does; it reads and writes nothing itself.

pub mod answer;
pub mod apply;
pub mod auto_finish;
mod branch_red;
pub mod clock;
pub mod counted;
pub mod decide;
pub mod events;
pub mod finish;
/// The gate of a cycle start: the poll's ask of the door before a start,
/// which reads and writes nothing of the host itself.
pub mod gatestep;
pub mod pins;
pub mod poll;
pub mod questions;
pub mod read;
pub mod refresh;
pub mod settings;
pub mod snapshot;
pub mod starts;
pub mod text;

/// Who credits each approval of a test's snapshot, shared with the fixtures.
#[cfg(test)]
#[path = "../tests/common/credits.rs"]
mod case_credits;

pub use decide::{decide, decide_held, Action, Decision, PlanStep};
pub use settings::Settings;
pub use snapshot::Snapshot;
pub use tehas_core::slice;
