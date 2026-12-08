//! The Rust side of `api/adapter`, the world `adapter`, as wasmtime
//! generates it: one set of bindings for the whole world. The shim calls
//! its exports; `http`'s gate answers its import `http`, `blobs::Files`
//! its import `blobs`, and the adapter host's own side of the other
//! imports joins with it.

wasmtime::component::bindgen!({
    path: "../../api/adapter",
    world: "adapter",
    // The laws compare answers.
    additional_derives: [PartialEq],
});
