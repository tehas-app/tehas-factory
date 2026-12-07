//! The host's side of `api/adapter/http.wit`, as wasmtime generates it. The
//! world `adapter` does not import `http` yet, so the bindings come from a
//! world of this one import; the ports' types are the world's own.

wasmtime::component::bindgen!({
    path: "../../api/adapter",
    inline: "
        package tehas:adapter-host;

        world http-host {
          import tehas:adapter/http@2.0.0;
        }
    ",
    world: "tehas:adapter-host/http-host",
    with: {
        "tehas:adapter/outcome": crate::bindings::tehas::adapter::outcome,
    },
    // The laws compare answers.
    additional_derives: [PartialEq],
});
