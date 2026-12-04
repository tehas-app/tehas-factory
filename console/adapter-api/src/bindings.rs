//! The Rust side of `api/adapter`, the world `adapter`, as wasmtime
//! generates it. The shim calls its exports; the adapter host's own side
//! of the imports joins with it.

wasmtime::component::bindgen!({
    path: "../../api/adapter",
    world: "adapter",
    // The laws compare answers.
    additional_derives: [PartialEq],
});
