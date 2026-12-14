//! The hostile test kit (plugin spec 10.10, threat model 11.4): the
//! fake supplier and fake upstream that attack, the chain that runs
//! them in process beside the served adapter host, and the laws of the
//! part 11 rows they hold. Everything here runs in `cargo test`: no
//! network beyond loopback, no privileged runner.
//!
//! The kit lives in `hostile/`; the laws sit with it, one file per
//! attack family. `common/` is the shared component fixture the other
//! files of this directory use too.

pub mod common;
pub mod hostile;
