//! A cycle's supervisor in Rust (#256). `report` takes what an ended cycle
//! left and the answers GitHub gives, and returns what to do with them, and
//! `apply` does it. `pin` gives a cycle its own copy of the code.
//! `clock` measures a cycle on a clock that stops while the VM is saved,
//! and `freeze` says what the watch does for a frozen cycle.
//! `renew` keeps a cycle's GitHub token fresh and says what went wrong.
//! `finish` opens a pull request from what a cycle that stopped left.
//! `after` does what follows a cycle's record, and `ran_with` says what a
//! cycle ran with.
//! `caps` reads what an image says its runner can do.
//! `index` builds the code index a cycle's agents search.
//! `sandbox` prints the docker options of a container for the commands that
//! keep their docker line in bash.
//! `work` is tehas work: `start` holds a start to its approval before anything
//! of it is written, `gives` fetches what the issue links, `prepare` makes what
//! a container starts from, `conflict` reads whether a refresh's pull request
//! conflicts before one starts, and `watch` starts a cycle's container and sees it
//! to its end. `progress` summarises what the runner wrote; `runner` reads
//! the runner's result and stream into types, by the rules of `loose`.
//! `supervise` starts a cycle, runs tehas work and sees to its report, and
//! `events` raises what it recorded: `hook`, the plugins' bridge, asks for
//! the plugins' hooks on the change it offered.
//! `merge` makes a conflicted pull request's merge with one run of the coding
//! agent, inside the bounds `resolve` sets; nothing starts it yet.
//! `forge` serves a cycle's container its forge.sock beside the relay.
//! `lock` takes the locks of a cycle, tehas work and the index, and hands them
//! down to what they start.

pub mod after;
pub mod apply;
mod attended;
pub mod caps;
pub mod clock;
pub mod conflict;
pub mod container_gh;
mod cut;
pub mod end_failed;
pub mod events;
pub mod facts;
pub mod finish;
pub mod forge;
pub mod freeze;
pub mod gives;
mod held;
pub mod host;
mod host_git;
pub mod index;
pub mod last_attempt;
pub mod lock;
pub mod loose;
pub mod merge;
pub mod merge_hold;
pub mod merges;
pub mod pin;
pub mod prepare;
pub mod progress;
pub mod push_probe;
pub mod ran_with;
pub mod relay;
pub mod renew;
pub mod report;
pub mod resolve;
mod run_word;
pub mod runner;
pub mod sandbox;
pub mod scratch;
mod spelled;
pub mod start;
pub mod supervise;
mod tells;
pub mod watch;
pub mod work;

#[cfg(test)]
mod testenv;

pub use facts::Facts;
pub use report::{report, Report};
