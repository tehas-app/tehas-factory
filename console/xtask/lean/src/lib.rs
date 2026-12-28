//! The commands `.pi/work.json` gives pi-rukas's lean driver (src/lean.rs), one
//! test program's run of a roster (src/program.rs), how many run at once
//! (src/places.rs), their limit of open files (src/files.rs), the laws that run alone (src/timed.rs), the tests' scratch
//! folder (src/scratch.rs), and what `cargo metadata` says of the workspace, which `xtask select-tests`
//! reads too (src/workspace.rs).

pub mod files;
pub mod lean;
pub mod places;
pub mod program;
pub mod scratch;
pub mod timed;
pub mod workspace;
