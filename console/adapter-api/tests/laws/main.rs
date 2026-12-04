//! The ports' laws run against a component, one module for each handle the
//! adapter's world holds: the probe (`tests/probe`) answers the world from
//! the ports' fakes, and the shim reads it back as the ports' traits.

#[path = "../probe/mod.rs"]
mod probe;

mod code_host;
mod identity;
mod tickets;
