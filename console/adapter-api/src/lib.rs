//! The host side of the adapter's world, `tehas:adapter@2.0.0`, written
//! from `console/ports` into `api/adapter/adapter.wit` by `cargo xtask
//! adapter-wit` (docs/specs/2026-11-25-plugins-2.0.0-operator.md, 10.2),
//! and the caller's side of the adapter host's sockets (10.6).
//!
//! - `bindings`: what wasmtime generates from the WIT.
//! - `cross`: each port type to the world's and back, every answer held to
//!   the ports' rules on the way in.
//! - `shim`: the ports' traits over one pass's instance of an adapter.
//! - `frame`: the wire profile, version 1 (10.2): a pure codec over bytes,
//!   owned here so the host and the callers share one protocol owner.
//! - `sockets`: the five sockets and the port-set table (10.5), owned here
//!   for the same reason; the host binds them.
//! - `caller`: the caller's side of a socket: the frames this end sends
//!   and reads, with the host's questions answered as 10.2 asks.
//! - `site`: `tehas_ports::Site` over the adapter host's local socket
//!   (10.6): the callers take their ports from the operator's adapter
//!   (#3325).
//!
//! The laws of the WIT are in `tests/wit_laws.rs`; the ports' laws, run
//! through a component, in `tests/laws`, a module for each handle; the
//! caller's in `tests/caller_laws.rs`.

pub mod bindings;
pub mod caller;
pub mod cross;
pub mod frame;
pub mod shim;
pub mod site;
pub mod sockets;

pub use shim::Adapter;
