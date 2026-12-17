//! The adapter host, `tehas-adapter` (plugin spec 10.5, tehas-factory
//! #3339): the one process of the instance that reaches the network for
//! an adapter plugin, run as `tehas-ad-<id>` under its own unit, with an
//! empty home, a read-only root and no capabilities. It runs the adapter
//! shim of `tehas-adapter-api` over the adapter's wasm instance and
//! serves one socket per caller (10.5): the dispatcher, the cycle
//! supervisor, the console, the MCP server and the plugin gate each reach
//! it through the caller socket the operator names them, and the served
//! side checks each peer before it reads a frame of its.
//!
//! - `config`: what the host needs to start, read once and fail closed,
//!   and the child's config of its arguments alone (DS4 3.2).
//! - `peer`: the one audited peer check of a served connection (#4346),
//!   and the child's rule of its own account.
//! - `confine`: the child's fence, up before any thread: no_new_privs,
//!   Landlock and the small seccomp filter (DS4 3.2).
//! - `host`: the engine, the component, and the accept loop that brings
//!   a connection to `tehas_adapter_api::serve`.
//! - `fetch`: the fetch-only one-shot of 10.8.
//!
//! The client toward an upstream (5.2, 10.4) is `egress`: its settings,
//! its TLS and every request through it, built once at start.
//!
//! The host reads nothing of the login user's home: not the settings,
//! not the state store, not the keys (10.5; the unit hides the home
//! besides). Its laws are in `tests/adapter_host_laws.rs`.

// The laws the crate keeps beside its source share the fixture of its
// own laws, which names the crate as they do.
#[cfg(test)]
extern crate self as tehas_adapter;

pub mod config;
pub mod confine;
pub mod egress;
pub mod fetch;
pub mod host;
pub mod peer;
