//! The imports a component may declare (docs/specs/2026-11-25-plugins-2.0.0-operator.md,
//! 10.2: "Imports, what the host provides, and nothing else"). The allowed
//! set is the world's own interfaces, what the host gives it, plus the
//! three asks a component's own build may make: wasi:random, wasi:clocks
//! and wasi:io/poll. No files, git, model, sockets, environment or
//! arguments cross: 10.1 lists the imports of the built component with
//! `wasm-tools component wit`, and the host holds the same rule at its
//! own door, before any of the component's code runs.

use wasmtime::component::Component;
use wasmtime::Engine;

/// The packages whose interfaces may cross: the world's own, randomness,
/// and the clocks.
const PACKAGES: &[&str] = &["tehas:adapter/", "wasi:random/", "wasi:clocks/"];

/// The one wasi:io interface allowed: a component's own poll. Its streams
/// would carry bytes the host has not gated.
const POLL: &str = "wasi:io/poll";

/// The interface a component import names, without its version: wasmtime
/// names them `<pkg>/<iface>`, with `@<version>` where one is carried.
fn iface(name: &str) -> &str {
    name.split_once('@').map_or(name, |(iface, _)| iface)
}

/// Whether the component import `name` is one the adapter may declare.
fn allowed(name: &str) -> bool {
    let iface = iface(name);
    iface == POLL || PACKAGES.iter().any(|pkg| iface.starts_with(pkg))
}

/// The imports of `component`, held to the world. A component that asks
/// beyond it is refused before it is instantiated, and the error names
/// every ask it refused, sorted, so the vetting says all of what it found.
pub fn check(component: &Component, engine: &Engine) -> wasmtime::Result<()> {
    let ty = component.component_type();
    let mut out: Vec<&str> = ty
        .imports(engine)
        .filter(|(name, _)| !allowed(name))
        .map(|(name, _)| iface(name))
        .collect();
    if out.is_empty() {
        return Ok(());
    }
    out.sort_unstable();
    out.dedup();
    Err(wasmtime::format_err!(
        "the adapter imports {}, which is not the adapter world, wasi:random, wasi:clocks or wasi:io/poll (10.2)",
        out.join(", ")
    ))
}
