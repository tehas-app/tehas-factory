//! The Rust side of `api/wit`, the world `plugin`, as wasmtime generates it.
//! The engine links these traits; `crate::host::Host` is their one
//! implementation, over the ports.

wasmtime::component::bindgen!({
    path: "../../api/wit",
    world: "plugin",
    // A handle the guest names that the host does not hold traps, as
    // wasmtime's resource tables do.
    imports: { default: trappable },
    // The laws compare answers.
    additional_derives: [PartialEq],
});
