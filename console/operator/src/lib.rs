//! The operator: it runs every plugin on wasmtime, under limits
//! (docs/specs/2026-11-25-plugins-2.0.0-operator.md, parts 1 and 1.4).
//!
//! - `limits`: a run's memory, time and fuel, and the cause a run is
//!   trapped for.
//! - `deadline`: the deadline of a host call (H2), which epoch and fuel do
//!   not reach, and the cap on a run's calls left running past it.
//! - `imports`: every host function of the world, each linked under its
//!   deadline and run through it.
//! - `files`: the run's real files, answered from the narrow view core
//!   prepared and the run's own directories.
//! - `lines`: the run's log lines, held to the caps of part 1.4.
//! - `channel`: the run's `git` and `model` ports, its channel to core:
//!   one request frame out and its answer back for each call, in the
//!   codec of `tehas_core::plugin::channel`.
//! - `hostfns`: the `fs`, `log`, `git` and `model` host functions, each
//!   linked through `imports` over the ports of `tehas_plugin_api`.
//! - `slots`: the cap on runs at once.
//! - `run`: the operator itself, one store and one instance for each run,
//!   and the exports a run's body calls.
//! - `rundirs`: each run's own directories under the operator's directory,
//!   made new at 0700 for the run and taken away by handle when the run
//!   ends, and the kept directory one plugin's runs share between them.
//! - `cases`: the runner of a plugin's tests on the world `plugin-test`
//!   and the fakes, which the program's `test` (src/main.rs) runs for
//!   `tehas plugin test`.
//! - `vet`: the vetting of part 3 the program's `vet` answers for
//!   `tehas plugin check` and `tehas plugin review`: the parse through
//!   the engine every JavaScript of a plugin is loaded into, and part
//!   1.1's audit of each module.
//! - `service`: the door every ask of a run passes: the peer check, the
//!   cap at the door, the keyed ask, and the run through `run` with the
//!   `wasm` and `run` rows standing in. The program's `service` command
//!   answers it on the socket systemd hands.
//! - `ask`: how the chain reads one ask of the operator: the one way its
//!   ending becomes a gate's reading, and the asker's side of the door's
//!   wire.
//!
//! The laws are in `tests/limits.rs`, `tests/fs_laws.rs`,
//! `tests/log_laws.rs`, `tests/git_laws.rs` and `tests/model_laws.rs`, on
//! WAT components, in `tests/vet_laws.rs`, in `tests/nofollow_laws.rs`
//! and `tests/walk_laws.rs` for the opens that follow no link (the
//! fallback walk stands in a binary of its own, its switch being one of
//! the whole process), in `tests/rundir_laws.rs` for the run directories
//! the door places, and in `tests/service_laws.rs` and `tests/ask_laws.rs`
//! for the door and the gate's reading of one ask.

pub mod ask;
pub mod cases;
mod channel;
mod deadline;
mod files;
mod hostfns;
mod imports;
mod limits;
mod lines;
mod run;
pub mod rundirs;
pub mod service;
mod slots;
pub mod vet;

pub use channel::CoreChannel;
pub use deadline::{CALLS, FS_CALL, GIT_CALL, MODEL_CALL};
pub use files::{Files, Roots, WRITE_CAP};
pub use hostfns::{add_fs, add_git, add_log, add_model};
pub use imports::{Imports, HOST_CALLS};
pub use limits::{Cause, Limits, MAX_TIME, MEMORY};
pub use lines::{Lines, LINE_MAX, TOTAL_MAX};
pub use run::{Ended, Exports, Operator, RUNS};
