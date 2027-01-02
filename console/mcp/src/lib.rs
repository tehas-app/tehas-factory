//! A read-only MCP server over the files a factory publishes under live/,
//! the sessions snapshot, the outcomes counts and the logs, the dispatcher's
//! and refresh's own logs among them. `read` is the read interface, which
//! gives the same facts over HTTPS by a program of its own.

pub mod args;
pub mod conform;
pub mod decisions;
pub mod disk;
pub mod egress;
pub mod error;
pub mod events;
pub mod git;
pub mod http;
pub mod keys;
pub mod logs;
pub mod outcomes;
pub mod outcomes_schema;
pub mod park;
pub mod read;
pub mod read_front;
pub mod rpc;
pub mod sessions;
pub mod snapshot;
pub mod spec;
pub mod tickets;
pub mod tools;
