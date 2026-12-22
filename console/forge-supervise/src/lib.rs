//! The supervisor's side of forge.sock (tehas-app/tehas-factory#5666): a
//! container asks a port method of the adapter host through it, and holds
//! no token, no scope and no handle of its own.
//!
//! - `wire`: the frame a container writes, a 4-byte length and exactly
//!   `{port, method, args}`, read strictly; and the frames it is answered
//!   with, a stream's data and the call's end.
//! - `allow`: the closed list of port methods a container may ask.
//! - `lend`: whose session the supervisor serves, what each call is asked
//!   as, and the token it is lent.
//! - `args`: a call's arguments read as the method's own types and written
//!   again, so no byte of the container's reaches the host as it came.
//! - `edge`: the socket's accept loop, and the calls it asks of the
//!   adapter host on each container connection's behalf.
//!
//! The decisions (`wire`, `allow`, `lend`, `args`) are pure; the socket
//! and the host stand in `edge` alone.

// The relay's rules (the next step of this crate) mask a write's text
// with the core's mask; the dependency stands with the crate's first
// commit so its build and its proofs are the ones it keeps.
use tehas_core as _;

pub mod allow;
pub mod args;
pub mod edge;
pub mod lend;
pub mod wire;

// The fuzz body of the fuzz workspace's `forge_frame` target, and its
// fixed corpus run as a unit test. A build for shipping leaves it out.
#[cfg(any(feature = "fuzzing", test))]
#[doc(hidden)]
pub mod fuzz;

#[cfg(any(kani, test))]
mod proofs;
