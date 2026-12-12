//! The host side of the plugins' world, `tehas:plugin@2.0.0`, written once in
//! `api/wit/plugin.wit` (docs/specs/2026-11-25-plugins-2.0.0-operator.md,
//! part 5, and the floating file's part 5).
//!
//! - `bindings`: what wasmtime generates from the WIT.
//! - `port`: one trait for each interface, which the operator and the fakes
//!   implement.
//! - `grant`: a run's grants and the rules of its paths and arguments.
//! - `budget`: what a run has left of its token and issue budgets, shared
//!   with its `run.module` children.
//! - `ctx`: the run's context, the JSON `driver.run` is called with.
//! - `host`: the imports, each call held to `grant` before its port.
//! - `fake`: the ports again, in memory, for a plugin's tests.
//!
//! The laws of the WIT are in `tests/wit_laws.rs`, those of the grants in
//! `tests/grant_laws.rs`, those of the fakes, through a WAT component, in
//! `tests/fake_laws.rs`.

pub mod bindings;
pub mod budget;
pub mod ctx;

// The fuzz bodies of #3352, for the workspace in ../../fuzz, and the
// fixed corpora that run as unit tests at the foot of src/fuzz.rs. A
// build for shipping leaves them out.
#[cfg(any(feature = "fuzzing", test))]
#[doc(hidden)]
pub mod fuzz;

pub mod fake;
pub mod grant;
pub mod host;
pub mod port;
