//! The operator: it runs every plugin on wasmtime, under limits
//! (docs/specs/2026-11-25-plugins-2.0.0-operator.md, parts 1 and 1.4).
//!
//! - `limits`: a run's memory, time and fuel, and the cause a run is
//!   trapped for.
//! - `deadline`: the deadline of a host call (H2), which epoch and fuel do
//!   not reach, and the cap on a run's calls left running past it.
//! - `imports`: every host function of the world, each linked under its
//!   deadline and run through it.
//! - `slots`: the cap on runs at once.
//! - `run`: the operator itself, one store and one instance for each run,
//!   and the exports a run's body calls.
//! - `cases`: the runner of a plugin's tests on the world `plugin-test`
//!   and the fakes, which the program's `test` (src/main.rs) runs for
//!   `tehas plugin test`.
//!
//! The laws are in `tests/limits.rs`, on WAT components.

pub mod cases;
mod deadline;
mod imports;
mod limits;
mod run;
mod slots;

pub use deadline::{CALLS, FS_CALL, GIT_CALL, MODEL_CALL};
pub use imports::{Imports, HOST_CALLS};
pub use limits::{Cause, Limits, MAX_TIME, MEMORY};
pub use run::{Ended, Exports, Operator, RUNS};
