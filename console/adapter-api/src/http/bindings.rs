//! The host's side of `api/adapter/http.wit`, as wasmtime generates it from
//! the world `http-host`, which imports `http` alone until the world
//! `adapter` does.

wasmtime::component::bindgen!({
    path: "../../api/adapter",
    world: "http-host",
    // The laws compare answers.
    additional_derives: [PartialEq],
});
