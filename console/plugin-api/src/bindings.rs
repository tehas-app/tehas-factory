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

/// The world's text, which names its package and version once.
const WIT: &str = include_str!("../../../api/wit/plugin.wit");

/// The full name of the world's interface `name`, as a component imports or
/// exports it, from the world's `package <name>@<version>;`:
/// `driver` is `<package>/driver@<version>`. The test world's interfaces
/// (`fake`, `tests`) are of the same package.
pub fn interface(name: &str) -> Option<String> {
    let (package, version) = WIT.lines().find_map(|l| {
        l.strip_prefix("package ")?
            .strip_suffix(';')?
            .split_once('@')
    })?;
    Some(format!("{package}/{name}@{version}"))
}
