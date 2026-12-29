//! The reads of a snapshot: run (the bounded calls of the store and the
//! host's own tools), store, host and models (the endpoints and the sandbox
//! image), retry (which read is tried again), put together by build; board,
//! the board port's answer in the shapes build reads; github, the page's
//! shapes the rules read.

pub mod board;
pub mod build;
pub mod checks;
pub mod comments;
pub mod credit;
pub mod host;
pub mod models;
pub mod own;
pub mod queue_shapes;
pub mod retry;
pub mod run;
pub mod store;
pub mod titles;
pub mod who;
