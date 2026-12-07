//! The host side of the adapter's world, `tehas:adapter@2.0.0`, written
//! from `console/ports` into `api/adapter/adapter.wit` by `cargo xtask
//! adapter-wit` (docs/specs/2026-11-25-plugins-2.0.0-operator.md, 10.2).
//!
//! - `bindings`: what wasmtime generates from the WIT.
//! - `cross`: each port type to the world's and back, every answer held to
//!   the ports' rules on the way in.
//! - `imports`: the check the host's loader runs on a component's imports
//!   before it is instantiated; the loader joins with the adapter host
//!   (#3339).
//! - `shim`: the ports' traits over one pass's instance of an adapter.
//! - `http`: `http.request`, the host function an adapter reaches the
//!   network by, in `api/adapter/http.wit`.
//!
//! The laws of the WIT are in `tests/wit_laws.rs`; the ports' laws, run
//! through a component, in `tests/laws`, a module for each handle, and
//! the import check's in `tests/laws/imports.rs`.

pub mod bindings;
pub mod cross;
pub mod http;
pub mod imports;
pub mod shim;

pub use shim::Adapter;
