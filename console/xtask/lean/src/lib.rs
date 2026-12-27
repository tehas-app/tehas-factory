//! The commands `.pi/work.json` gives pi-rukas's lean driver (src/lean.rs), one
//! test program's run of a roster (src/program.rs), and
//! what `cargo metadata` says of the workspace, which `xtask select-tests`
//! reads too (src/workspace.rs).

pub mod lean;
pub mod program;
pub mod workspace;
