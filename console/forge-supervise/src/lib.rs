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
//! - `rules`: the relay's rules, held on a cycle's writes: the text as
//!   posted, the cycle's scope and count, the time, and the make.
//! - `edge`: the socket's accept loop, and the calls it asks of the
//!   adapter host on each container connection's behalf.
//!
//! The decisions (`wire`, `allow`, `lend`, `args`, and `rules` but its
//! make) are pure; the socket and the host stand in `edge` alone.

pub mod allow;
pub mod args;
pub mod edge;
pub mod lend;
pub mod rules;
pub mod wire;

// The fuzz body of the fuzz workspace's `forge_frame` target, and its
// fixed corpus run as a unit test. A build for shipping leaves it out.
#[cfg(any(feature = "fuzzing", test))]
#[doc(hidden)]
pub mod fuzz;

#[cfg(any(kani, test))]
mod proofs;
