//! The host holds a component's imports to the world before it
//! instantiates it (docs/specs/2026-11-25-plugins-2.0.0-operator.md,
//! 10.2: "Imports, what the host provides, and nothing else"; 10.1's
//! check of the built component's imports held at the door). The allowed
//! set is the world's own interfaces plus the three asks a component's
//! own build may make: wasi:random, wasi:clocks and wasi:io/poll. The
//! probe of `Kind::Foreign` is built against one world of
//! `tests/imports/wit` each, and every such world imports one interface
//! beyond the site; each that is not on the list must be refused, by
//! name, before any of the component's code runs.

// One probe fixture, two test binaries: the laws binary uses the parts of
// it this one does not, so they read as dead here.
#[path = "probe/mod.rs"]
#[allow(dead_code)]
mod probe;

use std::sync::Arc;

use probe::Kind;
use tehas_adapter_api::imports;
use tehas_ports::fake::{FakeSite, World};

/// The component of `kind` and the engine that built it.
fn built(
    kind: Kind,
) -> (
    &'static wasmtime::Engine,
    &'static wasmtime::component::Component,
) {
    let (engine, component, _) = probe::probe(kind);
    (engine, component)
}

#[test]
fn the_forward_probe_asks_the_world_and_nothing_else() {
    let (engine, component) = built(Kind::Forward);
    imports::check(component, engine).expect("the probe asks the world's own only");
}

#[test]
fn the_random_the_clocks_and_poll_are_allowed() {
    let (engine, component) = built(Kind::Foreign("with-wasi"));
    imports::check(component, engine)
        .expect("randomness, the clocks and poll are a component's own asks");
}

/// The probe of `world` asks `outside`: the check refuses it and names it.
fn refused(world: &'static str, outside: &str) {
    let (engine, component) = built(Kind::Foreign(world));
    let e = imports::check(component, engine)
        .expect_err(&format!("{world} asks {outside}, which the check refuses"));
    let text = e.to_string();
    assert!(text.contains(outside), "{text} does not name {outside}");
}

#[test]
fn files_sockets_a_terminal_and_byte_streams_are_refused() {
    refused("with-filesystem", "wasi:filesystem/types");
    refused("with-sockets", "wasi:sockets/udp");
    refused("with-cli", "wasi:cli/stdout");
    refused("with-io-streams", "wasi:io/streams");
}

#[test]
fn another_world_under_the_tehas_name_is_refused_too() {
    refused("with-snoop", "tehas:snoop/peek");
}

#[test]
fn the_adapter_refuses_the_component_at_its_door() {
    // Making the instance is where the host meets the component: the
    // check speaks before any linking, and names the import it refused.
    let e = probe::made(
        FakeSite::new(&World::new()),
        probe::Lie::None,
        Arc::default(),
        probe::MEMORY,
        Kind::Foreign("with-filesystem"),
    )
    .err()
    .expect("an adapter of a component that reads files is not made");
    let text = e.to_string();
    assert!(
        text.contains("wasi:filesystem/types"),
        "the door names what it refused: {text}"
    );
    assert!(
        text.contains("(10.2)"),
        "the check refused it, not the linker: {text}"
    );
}
